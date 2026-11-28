import { describe, expect, it } from 'vitest';
import { availableLocales, fmt, t, tError } from './index';

describe('i18n', () => {
  it('carrega pt-BR', () => {
    expect(availableLocales()).toContain('pt-BR');
    expect(t('app-name')).toBe('DJPro');
  });

  it('plural em português', () => {
    expect(t('scan-result', { count: 1 })).toBe('1 música encontrada');
    expect(t('scan-result', { count: 2 })).toBe('2 músicas encontradas');
  });

  it('chave ausente aparece como a própria chave', () => {
    expect(t('nao-existe')).toBe('nao-existe');
  });

  it('erro desconhecido tem fallback', () => {
    expect(tError('codigo-inventado')).toBe(t('erro-desconhecido'));
  });

  it('formata tamanhos no padrão brasileiro', () => {
    expect(fmt.bytes(21.3 * 1024 ** 3)).toBe('21,3 GB');
    expect(fmt.duration(75)).toBe('1:15');
    expect(fmt.duration(3725)).toBe('1:02:05');
  });
});
