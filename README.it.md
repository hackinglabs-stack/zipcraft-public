# ZipCraft

*Read in English: [README.md](README.md)*

ZipCraft è un gestore di archivi indipendente e senza connessioni di rete, per
desktop e riga di comando, scritto in Rust. **Sviluppato da Hacking Labs APS.**

**Repository pubblico dei sorgenti.** Questa è la copia pubblicata e curata da Hacking Labs APS. I precedenti identificativi CI nella tabella delle verifiche si riferiscono al repository di sviluppo privato. Questa copia esegue i propri controlli su GitHub Actions.

[Prova la demo web pubblica](https://zipcraft-hackinglabs.hacking-labs-8961.chatgpt.site) · Esplora un archivio di esempio creato da ZipCraft o crea uno ZIP con un massimo di 20 file (10 MB totali). La demo usa fflate nel browser. L’app desktop usa il motore Rust.

Riprende le funzioni di
[ProZipHL](https://github.com/hackinglabs-stack/proziphl) con una nuova
architettura: un unico motore condiviso dall'applicazione desktop egui e dalla
CLI, back end dei formati in Rust puro e nessun codice `unsafe`.

> Stato: **0.3.0, pre-release**. Compilato e provato su Linux e in GitHub
> Actions su Linux e Windows Server (vedi [Verifiche](#verifiche)). Non ancora
> verificato su Windows 10/11 reali né su un desktop Pop!_OS/Ubuntu reale. Gli eseguibili **non sono firmati**.
> ZipCraft non è un prodotto ufficiale né approvato da UCS Labs o ArtCraft.

![ZipCraft, schermata iniziale](docs/screenshots/zipcraft-home.png)

Trascina un singolo archivio sulla finestra per aprirlo, oppure usa **Apri…** (Ctrl+O). Per creare un archivio usa **Nuovo archivio…** (Ctrl+N).

![ZipCraft (italiano, tema chiaro)](docs/screenshots/zipcraft-it-light.png)

## Funzioni

- **Apri ed esplora** file ZIP, 7Z, TAR, TAR.GZ/XZ/BZ2/ZST/LZ4, CPIO, AR
  (anche pacchetti `.deb`), immagini ISO 9660 (nomi Joliet e Rock Ridge),
  CAB di Microsoft (non compressi, MSZIP, LZX), LHA/LZH (da -lh0- a -lh7-,
  -lzs-/-lz5-) e singoli GZ/XZ/BZ2/ZST/LZ4: struttura delle cartelle, filtro (testo o
  `*.txt`), selezione. Si leggono anche gli ZIP protetti con il vecchio
  ZipCrypto.
- **Crea** archivi ZIP o 7Z da file e cartelle, livello di compressione 0–9,
  password AES-256 facoltativa per ZIP.
- **Estrai** tutto o la selezione; i file già presenti sono **saltati** per
  impostazione predefinita e sostituiti solo se scegli *Sostituisci*.
- **Verifica** l'integrità senza scrivere nulla.
- **Modifica** ZIP e 7Z aggiungendo o rimuovendo voci: l'originale viene
  sostituito solo dopo che il nuovo archivio è stato scritto e verificato.
- **Anteprima** delle voci di testo UTF-8 (primi 256 KiB).
- Interfaccia in italiano e inglese, tema chiaro e scuro, navigazione da tastiera.
- Nessun accesso alla rete, nessuna telemetria, nessun servizio in background.

Il confronto completo con ProZipHL è in [docs/PARITY.md](docs/PARITY.md).
RAR, che ProZipHL può tentare tramite libarchive, **non è supportato**
(decisione in sospeso, vedi ROADMAP.md); le cartelle CAB compresse con Quantum
e i CAB divisi su più file sono elencati ma non estratti. TAR, CPIO, AR, ISO,
CAB, LZH e i formati a file singolo sono in sola lettura.

## Sicurezza dell'estrazione

Coperta da test automatici: le voci non finiscono mai fuori dalla cartella
scelta (sono rifiutati `../`, percorsi assoluti, prefissi di unità/UNC/flussi e
nomi di dispositivo di Windows); i collegamenti simbolici già presenti nella
destinazione non vengono mai seguiti; collegamenti e file speciali negli
archivi non vengono estratti; ogni file è scritto con un nome temporaneo e
rinominato solo quando è completo; limiti contro le «bombe» di
decompressione calcolati sui byte realmente prodotti (1 TiB in totale,
10 000:1 dopo il primo GiB, 1 000 000 di voci); restano sempre 256 MiB liberi,
controllati prima di ogni file e ogni 32 MiB.

## Installazione

| Piattaforma | Pacchetto | Note |
|---|---|---|
| Ubuntu / Pop!_OS 24.04 x86_64 | `zipcraft_0.3.0_amd64.deb` | `sudo apt install ./zipcraft_0.3.0_amd64.deb` |
| Linux x86_64 (glibc ≥ 2.39) | `ZipCraft-0.3.0-x86_64.AppImage` | `chmod +x` e avvia; `./ZipCraft-…AppImage cli --help` per la CLI |
| Windows 10/11 x64 | `ZipCraft-0.3.0-windows-x64-setup.exe` (programma di installazione, solo per l'utente corrente, senza diritti di amministratore) oppure lo zip portabile | non firmati: SmartScreen mostrerà un avviso; installazione silenziosa con `/S`; non ancora provati su Windows 10/11 reali |

Nessun pacchetto è ancora pubblicato: si compilano dai sorgenti (sotto).

## Riga di comando

```bash
zipcraft-cli create backup.zip Documenti foto.jpg --level 9
zipcraft-cli list backup.zip --tree
zipcraft-cli list backup.zip --filter '*.pdf' --json
zipcraft-cli test backup.zip
zipcraft-cli extract backup.zip -d uscita/ --entry Documenti/relazione.pdf
zipcraft-cli add backup.zip note.txt --into extra
zipcraft-cli remove backup.zip extra
read -rs PW; printf '%s\n' "$PW" | zipcraft-cli --password-stdin create segreto.zip file.txt
zipcraft-cli extract grande.zip -d uscita/ --max-total-size 20G --max-ratio 50000
```

I limiti di estrazione (predefiniti come in ProZipHL) si possono cambiare per
singola esecuzione: `--max-entries N` (1 000 000), `--max-total-size DIM`
(1T), `--max-ratio N` (10 000, controllato dopo il primo GiB) e
`--min-free-space DIM` (256M); le dimensioni accettano `K`, `M`, `G`, `T`
(potenze di 1024).

Codici di uscita: `0` riuscito, `1` errore (anche quando una voce è stata
rifiutata per sicurezza), `2` uso errato, `130` annullato con Ctrl+C. `--json`
stampa un unico documento JSON sullo standard output. Le password si leggono
dallo standard input (`--password-stdin`) o da un prompt senza eco
(`--ask-password`), mai dalla riga di comando. `--lang it` forza l'italiano.

## Compilazione dai sorgenti

Rust stabile (1.95 o successivo). Su Ubuntu/Pop!_OS non servono pacchetti
`-dev`; l'applicazione carica OpenGL, X11/Wayland e xkbcommon all'avvio.

```bash
cargo build --release --locked
./target/release/zipcraft            # applicazione desktop
./target/release/zipcraft-cli --help # riga di comando
cargo xtask ci                       # tutti i controlli di qualità (serve cargo-deny)
packaging/build-deb.sh               # dist/zipcraft_<versione>_amd64.deb
APPIMAGE_RUNTIME=/percorso/runtime-x86_64 packaging/build-appimage.sh
packaging/build-windows.sh           # compilazione incrociata da Linux (MinGW-w64); installer se NSIS è presente
```

## Verifiche

| Controllo | Dove | Esito |
|---|---|---|
| `cargo xtask ci` (fmt, SPDX, posizione dei test, scelte di licenza, clippy `-D warnings`, 79 test, test con `LC_ALL=C`, cargo-deny, build release; Rust 1.100.1) | sessione cloud Linux, 25/12/2026 | superato |
| Confronto con archivi creati da GNU cpio 2.15, GNU ar 2.42, genisoimage 1.1.11, xorriso 1.5.6, lz4 1.9.4, gcab 1.6, jlha-utils 0.1.6 (-lh5-/-lh6-/-lh7-, livelli di intestazione 0–2) | idem | superato |
| Prova con input danneggiati: 60 000 archivi troncati o alterati, compresi CAB e LZH (release, 25/12/2026); prima di CAB/LZH 48 000 + 18 000 in debug (24/12/2026) | idem | superato: nessun panic, nessuna scrittura fuori dalla destinazione |
| `.deb` 0.3.0 (commit cc648cb): lintian (nessun errore o avviso), installato con apt, andata e ritorno con la CLI su un CAB di gcab (MSZIP) e un LZH di jlha (-lh7-), opzione dei limiti, avvio GUI sotto Xvfb (LZH, italiano) | sessione cloud Linux, 25/12/2026 | superato |
| AppImage 0.3.0: andata e ritorno CLI (LZH) e avvio GUI sotto Xvfb (CAB, inglese) | idem | superato |
| Windows 0.3.0 compilato da Linux (MinGW): icona (8 dimensioni) e informazioni di versione in `zipcraft.exe` lette con pefile; importa solo DLL di sistema | idem | superato; **non eseguito** (qui non c'è Windows) |
| GitHub Actions, entrambi i job, 0.3.0 | run 51716750538, commit b36615b | superato: Linux `cargo xtask ci` con le prove gcab e jlha eseguite (non saltate), lintian, andata e ritorno del `.deb`; Windows 77 test, icona e informazioni di versione controllate, installer installazione/avvio/disinstallazione |
| GitHub Actions, job Linux (ubuntu-24.04) | esecuzione 51503750459, commit 71e27f4 | superato: `cargo xtask ci` 9/9 con gli strumenti di confronto installati, lintian, andata e ritorno CLI dal `.deb` ed elenco del `.deb` stesso |
| GitHub Actions, job Windows (windows-latest = Windows Server) | stessa esecuzione | superato: clippy, 69 test (2 test sui collegamenti solo Unix non compilati; confronti con strumenti Unix saltati o eseguiti se presenti sul runner), build release MSVC, andata e ritorno CLI, GUI aperta per 8 s (passaggio a Direct3D: sul runner manca OpenGL 2.0), installer NSIS: installazione silenziosa, avvio di CLI e GUI installate, disinstallazione che rimuove programma, collegamento e voce di registro |
| Zip portabile e installer Windows compilati da Linux (MinGW, NSIS 3.09) | sessione cloud | compilati; **non eseguiti** (Wine non si avvia in questo ambiente) |
| Macchine reali Pop!_OS / Ubuntu / Windows | — | **non ancora fatte** |

Tester: vedi [docs/TESTING.md](docs/TESTING.md).

## Documenti del progetto

[docs/PARITY.md](docs/PARITY.md) · [ROADMAP.md](ROADMAP.md) ·
[CHANGELOG.md](CHANGELOG.md) · [SECURITY.md](SECURITY.md) ·
[ATTRIBUTION.md](ATTRIBUTION.md) · [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) ·
[docs/LICENSING.md](docs/LICENSING.md) · [AGENTS.md](AGENTS.md)

## Licenza

Copyright © 2026 Hacking Labs APS. Per il codice e la documentazione originali di ZipCraft
puoi scegliere la licenza [MIT](LICENSE-MIT) oppure [Apache-2.0](LICENSE-APACHE).
Consulta le [condizioni](docs/LICENSING.md) e i [riconoscimenti a terzi](ATTRIBUTION.md).
