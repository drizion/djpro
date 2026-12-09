//! Decodificação para PCM mono em `f32`.

// Conversão da contagem de canais (≤ 32) para `f32` é exata.
#![allow(clippy::cast_precision_loss)]

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    time::Duration,
};

use symphonia::core::{
    audio::SampleBuffer,
    codecs::DecoderOptions,
    errors::Error as SymError,
    formats::FormatOptions,
    io::{MediaSource, MediaSourceStream},
    meta::MetadataOptions,
    probe::Hint,
};

use crate::{Error, Result};

/// Decodifica o arquivo inteiro e entrega blocos mono (média dos canais) ao `sink`, junto com
/// a taxa de amostragem. Devolve a taxa de amostragem.
///
/// Pacotes corrompidos no meio do arquivo são ignorados: uma faixa com um trecho ruim ainda
/// gera waveform.
///
/// # Errors
/// Formato desconhecido, arquivo ilegível ou sem faixa de áudio.
pub fn decode_mono(path: &Path, mut sink: impl FnMut(&[f32], u32)) -> Result<u32> {
    let mut mono: Vec<f32> = Vec::new();
    decode_interleaved(path, |samples, channels, rate| {
        mono.clear();
        mono.extend(
            samples
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
        sink(&mono, rate);
    })
}

/// Como [`decode_mono`], mas a partir de um arquivo já lido para a memória (ver
/// [`decode_interleaved_bytes`]).
///
/// # Errors
/// Formato desconhecido ou sem faixa de áudio.
pub fn decode_mono_bytes(
    bytes: Vec<u8>,
    extension: Option<&str>,
    mut sink: impl FnMut(&[f32], u32),
) -> Result<u32> {
    let mut mono: Vec<f32> = Vec::new();
    decode_interleaved_bytes(bytes, extension, |samples, channels, rate| {
        mono.clear();
        mono.extend(
            samples
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
        sink(&mono, rate);
    })
}

/// Decodifica o arquivo inteiro entregando blocos **intercalados** (L R L R…) com a contagem de
/// canais e a taxa de amostragem. Devolve a taxa de amostragem.
///
/// # Errors
/// Formato desconhecido, arquivo ilegível ou sem faixa de áudio.
pub fn decode_interleaved(path: &Path, sink: impl FnMut(&[f32], usize, u32)) -> Result<u32> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    decode_source(
        Box::new(RetryReader::new(file, len)),
        len,
        path.extension().and_then(|e| e.to_str()),
        sink,
    )
    .map(|(rate, _)| rate)
}

/// Como [`decode_interleaved`], mas a partir de um arquivo **já lido para a memória**. Serve
/// para ler o disco em sequência (rápido em HD) e decodificar sem depender dele. `extension` é
/// só uma dica do formato (`"mp3"`, `"flac"`…).
///
/// # Errors
/// Formato desconhecido ou sem faixa de áudio.
pub fn decode_interleaved_bytes(
    bytes: Vec<u8>,
    extension: Option<&str>,
    sink: impl FnMut(&[f32], usize, u32),
) -> Result<u32> {
    let len = bytes.len() as u64;
    decode_source(Box::new(std::io::Cursor::new(bytes)), len, extension, sink).map(|(rate, _)| rate)
}

/// Como [`decode_mono`], mas também conta os **problemas de integridade** do arquivo: pacotes que
/// não decodificaram e arquivo que termina antes da duração declarada (truncado). `0` = íntegro.
///
/// # Errors
/// Formato desconhecido, arquivo ilegível ou sem faixa de áudio.
pub fn decode_mono_checked(path: &Path, sink: impl FnMut(&[f32], u32)) -> Result<(u32, u64)> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let ext = path.extension().and_then(|e| e.to_str());
    decode_source(
        Box::new(RetryReader::new(file, len)),
        len,
        ext,
        mono_sink(sink),
    )
}

/// Como [`decode_mono_checked`], a partir do arquivo já lido para a memória.
///
/// # Errors
/// Formato desconhecido ou sem faixa de áudio.
pub fn decode_mono_bytes_checked(
    bytes: Vec<u8>,
    extension: Option<&str>,
    sink: impl FnMut(&[f32], u32),
) -> Result<(u32, u64)> {
    let len = bytes.len() as u64;
    decode_source(
        Box::new(std::io::Cursor::new(bytes)),
        len,
        extension,
        mono_sink(sink),
    )
}

/// Adapta um `sink` mono a um que recebe blocos intercalados.
fn mono_sink(mut sink: impl FnMut(&[f32], u32)) -> impl FnMut(&[f32], usize, u32) {
    let mut mono: Vec<f32> = Vec::new();
    move |samples, channels, rate| {
        mono.clear();
        mono.extend(
            samples
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
        sink(&mono, rate);
    }
}

fn decode_source(
    source: Box<dyn MediaSource>,
    len: u64,
    extension: Option<&str>,
    mut sink: impl FnMut(&[f32], usize, u32),
) -> Result<(u32, u64)> {
    let stream = MediaSourceStream::new(
        source,
        symphonia::core::io::MediaSourceStreamOptions {
            // 1 MiB (potência de 2): menos leituras em disco lento ou ocupado (HD USB).
            buffer_len: 1 << 20,
        },
    );
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| probe_error(&e, len))?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| Error::Unsupported("sem faixa de áudio".into()))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| Error::Unsupported(e.to_string()))?;

    let mut rate = track.codec_params.sample_rate.unwrap_or(0);
    let expected_frames = track.codec_params.n_frames;
    let (mut frames, mut bad) = (0_u64, 0_u64);
    let mut samples: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(Error::Decode(e.to_string())),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let block = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(e)) => {
                tracing::debug!(erro = e, "pacote ignorado");
                bad += 1;
                continue;
            }
            Err(e) => return Err(Error::Decode(e.to_string())),
        };
        let spec = *block.spec();
        rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let buf = samples.get_or_insert_with(|| SampleBuffer::new(block.capacity() as u64, spec));
        buf.copy_interleaved_ref(block);

        frames += (buf.samples().len() / channels) as u64;
        sink(buf.samples(), channels, rate);
    }
    if rate == 0 {
        return Err(Error::Decode("taxa de amostragem desconhecida".into()));
    }
    // Terminou antes da duração que o próprio arquivo declara: truncado.
    if expected_frames.is_some_and(|n| frames * 100 < n * 99) {
        bad += 1;
    }
    Ok((rate, bad))
}

/// Esperas entre tentativas quando o disco devolve uma leitura vazia antes do fim do arquivo.
const RETRY_DELAYS_MS: [u64; 5] = [50, 150, 400, 1000, 2000];

/// Leitor que não confunde uma falha momentânea do disco com o fim do arquivo.
///
/// Em HD USB saturado (ou com a conexão oscilando) uma leitura pode voltar vazia no meio do
/// arquivo. O symphonia trata isso como EOF e acusa "formato não suportado". Aqui, se a leitura
/// volta vazia mas a posição ainda está antes do tamanho conhecido, tentamos de novo com espera
/// crescente; esgotadas as tentativas, o erro é de E/S (não de formato).
struct RetryReader<R> {
    file: R,
    len: u64,
    pos: u64,
}

impl<R> RetryReader<R> {
    fn new(file: R, len: u64) -> Self {
        Self { file, len, pos: 0 }
    }
}

impl<R: Read + Seek> Read for RetryReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut attempt = 0;
        loop {
            let res = self.file.read(buf);
            let retryable = match &res {
                Ok(0) => !buf.is_empty() && self.pos < self.len,
                Ok(n) => {
                    self.pos += *n as u64;
                    return res;
                }
                Err(e) => e.kind() == io::ErrorKind::Interrupted || is_transient(e),
            };
            if !retryable {
                return res;
            }
            let Some(ms) = RETRY_DELAYS_MS.get(attempt) else {
                return Err(match res {
                    Err(e) => e,
                    Ok(_) => io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("leitura vazia em {} de {} bytes", self.pos, self.len),
                    ),
                });
            };
            tracing::warn!(
                pos = self.pos,
                len = self.len,
                tentativa = attempt + 1,
                "leitura falhou antes do fim do arquivo; tentando de novo"
            );
            std::thread::sleep(Duration::from_millis(*ms));
            // Garante que o ponteiro está onde achamos que está antes de repetir.
            self.file.seek(SeekFrom::Start(self.pos))?;
            attempt += 1;
        }
    }
}

/// Erros de E/S que costumam passar sozinhos (disco ocupado, timeout, conexão oscilando).
fn is_transient(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock | io::ErrorKind::ConnectionReset
    )
}

impl<R: Read + Seek> Seek for RetryReader<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.pos = self.file.seek(to)?;
        Ok(self.pos)
    }
}

impl<R: Read + Seek + Send + Sync> symphonia::core::io::MediaSource for RetryReader<R> {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

/// Traduz a falha do probe: arquivo curto demais ou erro de leitura não são "formato não
/// suportado" (era assim que um arquivo truncado ou um disco instável aparecia ao usuário).
fn probe_error(e: &SymError, len: u64) -> Error {
    match e {
        _ if len < 16 => Error::Decode(format!("arquivo vazio ou truncado ({len} bytes)")),
        SymError::IoError(io) => Error::Io(io::Error::new(io.kind(), io.to_string())),
        _ => Error::Unsupported(e.to_string()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::unwrap_in_result)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// Devolve leitura vazia nas primeiras `fail` chamadas, como um USB engasgado.
    struct Flaky {
        inner: Cursor<Vec<u8>>,
        fail: usize,
    }
    impl Read for Flaky {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.fail > 0 {
                self.fail -= 1;
                return Ok(0);
            }
            self.inner.read(buf)
        }
    }
    impl Seek for Flaky {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.inner.seek(to)
        }
    }

    #[test]
    fn leitura_vazia_antes_do_fim_e_repetida() {
        let data: Vec<u8> = (0..100).collect();
        let flaky = Flaky {
            inner: Cursor::new(data.clone()),
            fail: 2,
        };
        let mut r = RetryReader::new(flaky, 100);
        let mut out = Vec::new();
        r.read_to_end(&mut out).unwrap();
        assert_eq!(out, data);
    }

    #[test]
    fn leitura_vazia_persistente_vira_erro_de_es() {
        let flaky = Flaky {
            inner: Cursor::new(vec![0; 10]),
            fail: 100,
        };
        let mut r = RetryReader::new(flaky, 10);
        let err = r.read(&mut [0; 4]).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn fim_real_do_arquivo_nao_e_repetido() {
        let mut r = RetryReader::new(Cursor::new(vec![1, 2, 3]), 3);
        let mut out = Vec::new();
        r.read_to_end(&mut out).unwrap();
        assert_eq!(out, [1, 2, 3]);
    }

    #[test]
    fn arquivo_truncado_nao_e_formato_nao_suportado() {
        let dir = std::env::temp_dir().join("djpro-trunc-test");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("curto.mp3");
        std::fs::write(&f, [0xFF, 0xFB]).unwrap();
        let err = decode_interleaved(&f, |_, _, _| {}).unwrap_err();
        assert!(
            matches!(err, Error::Decode(ref m) if m.contains("truncado")),
            "{err}"
        );
    }
}
