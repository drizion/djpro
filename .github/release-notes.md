## Como instalar

| Sistema | Arquivo |
|---|---|
| Windows 10/11 (64 bits, Intel/AMD) | `DJPro_{{VERSION}}_x64-setup.exe` |
| Windows 11 em ARM (Snapdragon) | `DJPro_{{VERSION}}_arm64-setup.exe` |
| macOS 12+ (Apple Silicon e Intel) | `DJPro_{{VERSION}}_universal.dmg` |
| Linux (qualquer distribuição) | `DJPro_{{VERSION}}_amd64.AppImage` |
| Linux Debian/Ubuntu | `DJPro_{{VERSION}}_amd64.deb` |
| Linux Fedora/openSUSE | `DJPro-{{VERSION}}-1.x86_64.rpm` |

Os instaladores ainda **não são assinados**:

- **Windows**: se aparecer "O Windows protegeu o computador", clique em **Mais informações → Executar assim mesmo**. A instalação é por usuário e não pede administrador.
- **macOS**: arraste o DJPro para Aplicativos. Na primeira vez, clique com o botão direito no app → **Abrir** → **Abrir**. Se o macOS disser que o app está danificado, rode no Terminal: `xattr -dr com.apple.quarantine /Applications/DJPro.app`
- **Linux (AppImage)**: dê permissão de execução (`chmod +x DJPro_*.AppImage`) e abra.

Os arquivos de áudio nunca são alterados sem registro no histórico; "excluir" manda para a lixeira do sistema.

O DJPro procura versões novas sozinho e avisa; você atualiza por dentro do app. Instalações `.deb`/`.rpm` do Linux se atualizam baixando o pacote novo.
