<div align="center">

# 🔐 SAP Vault

**Cofre local cifrado e inicializador de conexões com um clique para SAP GUI**

<p>
  <a href="./README.md">
    <img src="https://img.shields.io/badge/🇺🇸_English-1a263e?style=for-the-badge" alt="English" />
  </a>
  <a href="./README.pt-BR.md">
    <img src="https://img.shields.io/badge/🇧🇷_Português-2ecc9a?style=for-the-badge" alt="Português" />
  </a>
</p>

<p>
  <img src="https://img.shields.io/badge/Rust-2024_Edition-orange?style=flat-square&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/GUI-egui_/_eframe-2ecc9a?style=flat-square" alt="egui" />
  <img src="https://img.shields.io/badge/Plataforma-Windows-0078D6?style=flat-square&logo=windows" alt="Windows" />
  <img src="https://img.shields.io/badge/Licença-MIT-blue?style=flat-square" alt="Licença MIT" />
</p>

</div>

---

## 💡 O Problema

Consultores, desenvolvedores e usuários-chave que atuam em vários sistemas SAP (ECC, S/4HANA, Fiori, Solution Manager, etc.) e ambientes (DEV, QAS, PRD) acabam digitando credenciais repetidamente ou recorrendo a planilhas e anotações em texto puro.

O **SAP Vault** resolve isso com um aplicativo desktop leve, portátil e em arquivo único: armazena suas credenciais em um cofre local fortemente cifrado e abre o SAP GUI diretamente no sistema, mandante, idioma e transação desejados com apenas um clique.

> **📸 Tela principal:**
> ![Tela Principal do SAP Vault](docs/main-screen-pt.png)

---

## ✨ Principais Recursos

- **Organização por Sistema e Ambiente:** Agrupe conexões por sistema (ex.: `ECC`, `S/4HANA`, `Solman`) e abas (`DEV`, `QAS`, `PRD`).
- **Reordenação por Arrastar e Soltar (Drag-and-Drop):** Reorganize sistemas na vertical e abas de ambientes na horizontal.
- **Menu de Contexto:** Clique com o botão direito em qualquer sistema ou aba para **Renomear** ou **Excluir** (com pop-up de confirmação).
- **Abertura com Um Clique:** Inicia o `saplogon.exe` / `saplgpad.exe` ou `sapshcut.exe` (quando o campo opcional `Descrição SAP / sysname` é preenchido).
- **Idioma e Transação Opcionais:** Botões rápidos para `PT`, `EN`, `ES` e `ZH`, além da seção expansível para outro idioma, SID, mandante, transação e `sysname`.
- **Templates Seguros para Equipes (JSON):** Exporte a estrutura de sistemas e ambientes **sem** usuários e sem senhas para que colegas importem a lista pronta e preencham apenas as próprias credenciais.
- **Backups Cifrados (`.svlt`):** Exporte e importe o cofre inteiro de forma simples.
- **Interface Multilíngue:** Alterne a interface entre **Português, Inglês, Espanhol e Chinês** a qualquer momento.
- **Executável Portátil:** Um único `.exe`, sem necessidade de instalar o Rust ou bibliotecas extras.

---

## 🛡️ Arquitetura e Destaques de Segurança

Todos os dados sensíveis ficam **100% locais** na sua máquina (`%LOCALAPPDATA%\SAP Vault\vault.svlt`).

- **Criptografia Autenticada:** O conteúdo do cofre é cifrado com **XChaCha20-Poly1305** usando nonce aleatório de 24 bytes gerado via CSPRNG do sistema (`getrandom`).
- **Derivação de Chave:** A chave é derivada da sua senha mestra (mínimo de 10 caracteres) via **Argon2id** (`v0x13`, 64 MiB de memória, 3 iterações, 1 thread) com salt aleatório de 16 bytes.
- **Dados Autenticados Adicionais (AAD):** O cabeçalho/formato do cofre é autenticado via AAD contra adulteração — qualquer byte modificado impede a abertura.
- **Higiene de Memória:** Usa `zeroize` (`Zeroizing` + `Drop`) para limpar chaves, buffers em texto claro e senhas da memória ao bloquear ou encerrar o app.
- **Proteção contra Desfazer (`Ctrl+Z`):** Os campos de senha limpam explicitamente o histórico de desfazer do `egui` (`clear_undoer`).
- **Gravação Atômica:** Cofre e configurações são gravados com `atomicwrites` para evitar corrupção em caso de falha ou fechamento inesperado.
- **Sem Telemetria / Sem Logs de Execução:** O app não faz conexões de rede e não grava logs de comando no disco.

---

## ⚠️ Limitações

- **Abertura apenas no Windows:** A integração de abertura do SAP GUI (`saplogon.exe` / `sapshcut.exe`) é voltada para Windows.
- **Senha na Linha de Comando:** Para realizar o login automático no SAP GUI, o app passa `-pw="..."` como argumento ao iniciar o `saplogon.exe` / `sapshcut.exe`. No Windows, outros processos do mesmo usuário ou com privilégios administrativos (como ferramentas de EDR/auditoria) conseguem inspecionar argumentos de inicialização. Essa é uma limitação do mecanismo de atalho do próprio SAP GUI.
- **Sem Recuperação de Senha Mestra:** Se a senha mestra for esquecida, não existe backdoor nem recuperação — o cofre cifrado não pode ser reaberto.
- **Executável sem Assinatura Digital:** O binário compilado nas Releases não possui assinatura digital, então o Windows Defender SmartScreen ou antivírus corporativos podem exibir aviso de "editor desconhecido" na primeira execução.
- **Não Substitui SSO Corporativo:** Siga sempre as políticas de segurança da informação da sua empresa antes de utilizar gerenciadores de credenciais em ambientes produtivos.

---

## 🚀 Instalação

### Opção 1: Release Portátil (Recomendado)

1. Acesse a página de **[Releases](https://github.com/FabioJrGross/SapVault/releases/tag/v1.0)**.
2. Baixe o arquivo **`sap-vault.exe`** (e, opcionalmente, o **`sap-vault-template.json`** genérico).
3. Salve o `sap-vault.exe` em qualquer pasta e dê duplo clique para executar — não precisa instalar nada.
4. Na primeira execução, o app procura automaticamente o `saplogon.exe` / `saplgpad.exe` no disco `C:\` (ou abre o seletor para você apontar manualmente).

*Pré-requisitos:* Windows 10/11 e **SAP GUI for Windows** instalado.

<details>
<summary><b>Opção 2: Compilar a partir do Código-Fonte (Rust)</b></summary>

Com o [Rust](https://www.rust-lang.org/tools/install) (edition 2024) instalado:

```powershell
git clone [https://github.com/FabioJrGross/SapVault.git](https://github.com/FabioJrGross/SapVault.git)
cd SapVault
cargo test
cargo build --release
```

O executável portátil será gerado em `target\release\sap-vault.exe`.

</details>

---

## 📖 Instruções de Uso

1. **Criar ou Desbloquear o Cofre:** Na primeira vez, defina uma senha mestra (mínimo de 10 caracteres) ou importe um backup `.svlt` existente.
   > **📸 Criar cofre:**
   > ![Desbloquear Cofre](docs/new-vault-pt.png)
   
2. **Adicionar Sistemas e Ambientes (ou Importar Template):**
   - Clique em **`+ Adicionar sistema`** na barra lateral (ou em **`Importar template (.json)`** se o cofre estiver vazio).
   - Clique em **`+ Novo ambiente`** para cadastrar abas como `DEV`, `QAS` e `PRD`.
   - Use **`Exibir todos os campos`** para configurar `SID`, `Mandante`, `Transação` (opcional), `Descrição SAP / sysname` (opcional) e `Senha`.

3. **Entrar no SAP GUI:**
   - Selecione o sistema e a aba do ambiente, escolha o idioma de logon (`PT`, `EN`, `ES`, `ZH` ou outro) e clique em **`Entrar no SAP`**.

4. **Organizar e Manter:**
   - **Arraste e solte** sistemas ou abas de ambientes para reordenar.
   - Clique com o **botão direito** em qualquer item para **Renomear** ou **Excluir**.
   - Use **`Exportar template`** para compartilhar a estrutura com colegas sem expor logins ou senhas.
   - Use **`Bloquear cofre`** sempre que se afastar do computador.

> **📸 Todos os campos visíveis:**
> ![Detalhes do Ambiente](docs/all-fields-pt.png)

---

## 🤖 Sobre o Projeto (Aprendizado com IA)

Este projeto foi criado **com o auxílio de IA** como um projeto prático de aprendizado com dois objetivos:
1. Explorar o uso de **IA como copiloto no desenvolvimento de software** (arquitetura, revisão de segurança, refinamento de interface e depuração).
2. Aprender **Rust** (`egui`/`eframe`, bibliotecas de criptografia e integração com processos no Windows) para construir aplicações desktop leves, rápidas e modernas.

---

## 📄 Licença

Distribuído sob a **Licença MIT**. Consulte o arquivo `LICENSE` para mais detalhes.