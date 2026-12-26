// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Italian and English user-facing strings for ZipCraft.
//!
//! Every message is a [`Key`]; [`tr`] matches on it exhaustively, so a
//! missing translation is a compile error rather than a runtime surprise.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    It,
}

impl Lang {
    pub const ALL: [Self; 2] = [Self::It, Self::En];

    /// Language from a locale string such as `it_IT.UTF-8`.
    pub fn from_locale(locale: &str) -> Self {
        if locale.to_ascii_lowercase().starts_with("it") { Self::It } else { Self::En }
    }

    /// Language of the environment (`LC_ALL`, `LC_MESSAGES`, `LANG`).
    pub fn from_env() -> Self {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .find(|v| !v.is_empty() && v != "C" && v != "POSIX")
            .map(|v| Self::from_locale(&v))
            .unwrap_or_default()
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::It => "it",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.to_ascii_lowercase().as_str() {
            "en" => Some(Self::En),
            "it" => Some(Self::It),
            _ => None,
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::It => "Italiano",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    AppTagline,
    DevelopedBy,
    // Errors (by engine error code).
    ErrIo,
    ErrUnsupportedFormat,
    ErrUnsupportedOperation,
    ErrCorrupt,
    ErrPasswordRequired,
    ErrWrongPassword,
    ErrUnsafeEntryName,
    ErrLimitExceeded,
    ErrNoSpace,
    ErrCancelled,
    ErrInvalidArgument,
    ErrAlreadyExists,
    ErrNotFound,
    ErrVerificationFailed,
    // Results.
    ResTestOk,
    ResExtracted,
    ResSkippedExisting,
    ResRefused,
    ResWritten,
    ResSkippedSources,
    ResBinary,
    ResTruncated,
    ResEncryptedSkipped,
    // Table headers.
    ColName,
    ColSize,
    ColPacked,
    ColModified,
    ColKind,
    KindFile,
    KindFolder,
    KindLink,
    KindOther,
    FormatsHeader,
    Yes,
    No,
    // GUI.
    MenuOpen,
    MenuNew,
    MenuAdd,
    MenuRemove,
    MenuExtractAll,
    MenuExtractSelected,
    MenuTest,
    MenuPreview,
    MenuAbout,
    MenuTheme,
    MenuLanguage,
    Filter,
    FilterHint,
    Structure,
    AllEntries,
    SelectAll,
    SelectNone,
    Cancel,
    Close,
    Ok,
    Busy,
    Ready,
    NoArchive,
    NoArchiveHint,
    DropTitle,
    NoResults,
    EmptyFolder,
    EntriesCount,
    OneSelected,
    SelectedCount,
    PasswordTitle,
    PasswordPrompt,
    PasswordNotStored,
    ShowPassword,
    CreateTitle,
    CreateFormat,
    CreateLevel,
    CreateLevelHint,
    CreatePassword,
    CreateSources,
    CreateAddFiles,
    CreateAddFolder,
    CreateDestination,
    CreateChooseDestination,
    CreateOverwrite,
    CreateRun,
    ExtractTitle,
    ExtractDestination,
    ExtractChoose,
    ExtractSubfolder,
    ExtractConflicts,
    ExtractSkip,
    ExtractReplace,
    ExtractRun,
    AddTitle,
    AddInto,
    AddRun,
    RemoveConfirm,
    RemoveRun,
    PreviewTitle,
    ThemeLight,
    ThemeDark,
    AboutTitle,
    AboutBody,
    AboutNotAffiliated,
    AboutLicence,
    ShortcutsTitle,
    PathPlaceholder,
    Remove,
    UnavailableBusy,
    UnavailableNoArchive,
    UnavailableReadOnly,
    UnavailableNothingSelected,
    UnavailableNeedsSingleFile,
    Up,
}

/// The text of `key` in `lang`.
pub fn tr(lang: Lang, key: Key) -> &'static str {
    let (it, en) = pair(key);
    match lang {
        Lang::It => it,
        Lang::En => en,
    }
}

/// `tr` with `{0}`, `{1}`, ... replaced by `args`.
pub fn trf(lang: Lang, key: Key, args: &[&str]) -> String {
    let mut text = tr(lang, key).to_owned();
    for (i, arg) in args.iter().enumerate() {
        text = text.replace(&format!("{{{i}}}"), arg);
    }
    text
}

/// Message for an engine error code (`ErrorCode::as_str`).
pub fn error_key(code: &str) -> Key {
    match code {
        "io" => Key::ErrIo,
        "unsupported-format" => Key::ErrUnsupportedFormat,
        "unsupported-operation" => Key::ErrUnsupportedOperation,
        "corrupt" => Key::ErrCorrupt,
        "password-required" => Key::ErrPasswordRequired,
        "wrong-password" => Key::ErrWrongPassword,
        "unsafe-entry-name" => Key::ErrUnsafeEntryName,
        "limit-exceeded" => Key::ErrLimitExceeded,
        "no-space" => Key::ErrNoSpace,
        "cancelled" => Key::ErrCancelled,
        "already-exists" => Key::ErrAlreadyExists,
        "not-found" => Key::ErrNotFound,
        "verification-failed" => Key::ErrVerificationFailed,
        _ => Key::ErrInvalidArgument,
    }
}

fn pair(key: Key) -> (&'static str, &'static str) {
    match key {
        Key::AppTagline => ("Gestore di archivi ZIP e 7Z", "ZIP and 7Z archive manager"),
        Key::DevelopedBy => ("Sviluppato da Hacking Labs APS", "Developed by Hacking Labs APS"),
        Key::ErrIo => ("Errore di lettura o scrittura", "Read or write error"),
        Key::ErrUnsupportedFormat => ("Formato non supportato o non riconosciuto", "Unsupported or unrecognised format"),
        Key::ErrUnsupportedOperation => ("Operazione non disponibile per questo formato", "Operation not available for this format"),
        Key::ErrCorrupt => ("L'archivio è danneggiato o non valido", "The archive is damaged or invalid"),
        Key::ErrPasswordRequired => ("Serve una password", "A password is required"),
        Key::ErrWrongPassword => ("Password errata", "Wrong password"),
        Key::ErrUnsafeEntryName => ("Nome di voce non sicuro", "Unsafe entry name"),
        Key::ErrLimitExceeded => ("Limite di sicurezza superato: estrazione interrotta", "Safety limit exceeded: extraction stopped"),
        Key::ErrNoSpace => ("Spazio libero insufficiente sul disco di destinazione", "Not enough free space on the destination drive"),
        Key::ErrCancelled => ("Operazione annullata", "Operation cancelled"),
        Key::ErrInvalidArgument => ("Parametro non valido", "Invalid parameter"),
        Key::ErrAlreadyExists => ("Esiste già", "Already exists"),
        Key::ErrNotFound => ("Non trovato", "Not found"),
        Key::ErrVerificationFailed => (
            "La verifica dell'archivio scritto non è riuscita: l'originale è intatto",
            "The written archive failed verification: the original is untouched",
        ),
        Key::ResTestOk => ("Archivio integro: {0} file verificati, {1} byte", "Archive OK: {0} files checked, {1} bytes"),
        Key::ResExtracted => ("Estratti {0} file ({1} byte) in {2}", "Extracted {0} files ({1} bytes) to {2}"),
        Key::ResSkippedExisting => ("Saltati {0} file già presenti", "Skipped {0} existing files"),
        Key::ResRefused => ("Rifiutate per sicurezza {0} voci", "Refused {0} entries for safety"),
        Key::ResWritten => ("Archivio scritto e verificato: {0} ({1} voci)", "Archive written and verified: {0} ({1} entries)"),
        Key::ResSkippedSources => ("Elementi non inseriti: {0}", "Items not stored: {0}"),
        Key::ResBinary => ("Il contenuto non è testo: anteprima non disponibile", "The content is not text: no preview available"),
        Key::ResTruncated => ("Anteprima limitata ai primi 256 KiB", "Preview limited to the first 256 KiB"),
        Key::ResEncryptedSkipped => ("Voci cifrate non verificate (manca la password): {0}", "Encrypted entries not checked (no password): {0}"),
        Key::ColName => ("Nome", "Name"),
        Key::ColSize => ("Dimensione", "Size"),
        Key::ColPacked => ("Compresso", "Packed"),
        Key::ColModified => ("Modificato", "Modified"),
        Key::ColKind => ("Tipo", "Kind"),
        Key::KindFile => ("file", "file"),
        Key::KindFolder => ("cartella", "folder"),
        Key::KindLink => ("collegamento", "link"),
        Key::KindOther => ("speciale", "special"),
        Key::FormatsHeader => {
            ("formato   lettura  creazione  modifica  password(lettura/creazione)", "format    read     create     modify    password(read/create)")
        }
        Key::Yes => ("sì", "yes"),
        Key::No => ("no", "no"),
        Key::MenuOpen => ("Apri…", "Open…"),
        Key::MenuNew => ("Nuovo archivio…", "New archive…"),
        Key::MenuAdd => ("Aggiungi…", "Add…"),
        Key::MenuRemove => ("Rimuovi", "Remove"),
        Key::MenuExtractAll => ("Estrai tutto…", "Extract all…"),
        Key::MenuExtractSelected => ("Estrai selezione…", "Extract selection…"),
        Key::MenuTest => ("Verifica", "Test"),
        Key::MenuPreview => ("Anteprima", "Preview"),
        Key::MenuAbout => ("Informazioni", "About"),
        Key::MenuTheme => ("Tema", "Theme"),
        Key::MenuLanguage => ("Lingua", "Language"),
        Key::Filter => ("Filtro", "Filter"),
        Key::FilterHint => ("testo o *.txt", "text or *.txt"),
        Key::Structure => ("Struttura", "Structure"),
        Key::AllEntries => ("(radice)", "(root)"),
        Key::SelectAll => ("Seleziona tutto", "Select all"),
        Key::SelectNone => ("Deseleziona", "Select none"),
        Key::Cancel => ("Annulla", "Cancel"),
        Key::Close => ("Chiudi", "Close"),
        Key::Ok => ("OK", "OK"),
        Key::Busy => ("In corso: {0}", "Working: {0}"),
        Key::Ready => ("Pronto", "Ready"),
        Key::NoArchive => ("Nessun archivio aperto", "No archive open"),
        Key::DropTitle => ("Trascina qui un archivio", "Drop an archive here"),
        Key::NoArchiveHint => {
            ("Apri un archivio esistente o creane uno nuovo in formato ZIP o 7Z.", "Open an existing archive or create a new ZIP or 7Z file.")
        }
        Key::NoResults => ("Nessun risultato per questo filtro", "No entries match this filter"),
        Key::EmptyFolder => ("Questa cartella è vuota", "This folder is empty"),
        Key::EntriesCount => ("{0} voci", "{0} entries"),
        Key::OneSelected => ("1 selezionata", "1 selected"),
        Key::SelectedCount => ("{0} selezionate", "{0} selected"),
        Key::PasswordTitle => ("Password", "Password"),
        Key::PasswordPrompt => ("Questo archivio è protetto. Inserisci la password:", "This archive is protected. Enter the password:"),
        Key::PasswordNotStored => ("La password resta solo in memoria e non viene salvata.", "The password stays in memory only and is never saved."),
        Key::ShowPassword => ("Mostra", "Show"),
        Key::CreateTitle => ("Nuovo archivio", "New archive"),
        Key::CreateFormat => ("Formato", "Format"),
        Key::CreateLevel => ("Livello di compressione", "Compression level"),
        Key::CreateLevelHint => ("0 = nessuna, 9 = massima", "0 = store, 9 = maximum"),
        Key::CreatePassword => ("Password (solo ZIP, AES-256, facoltativa)", "Password (ZIP only, AES-256, optional)"),
        Key::CreateSources => ("File e cartelle da inserire", "Files and folders to include"),
        Key::CreateAddFiles => ("Aggiungi file…", "Add files…"),
        Key::CreateAddFolder => ("Aggiungi cartella…", "Add folder…"),
        Key::CreateDestination => ("File di destinazione", "Destination file"),
        Key::CreateChooseDestination => ("Scegli…", "Choose…"),
        Key::CreateOverwrite => ("Sostituisci se esiste già", "Replace if it already exists"),
        Key::CreateRun => ("Crea", "Create"),
        Key::ExtractTitle => ("Estrai file", "Extract files"),
        Key::ExtractDestination => ("Cartella di destinazione", "Destination folder"),
        Key::ExtractChoose => ("Scegli…", "Choose…"),
        Key::ExtractSubfolder => ("Sottocartella (facoltativa)", "Sub-folder (optional)"),
        Key::ExtractConflicts => ("File già presenti", "Existing files"),
        Key::ExtractSkip => ("Salta (consigliato)", "Skip (recommended)"),
        Key::ExtractReplace => ("Sostituisci", "Replace"),
        Key::ExtractRun => ("Estrai", "Extract"),
        Key::AddTitle => ("Aggiungi all'archivio", "Add to archive"),
        Key::AddInto => ("Cartella nell'archivio (facoltativa)", "Folder inside the archive (optional)"),
        Key::AddRun => ("Aggiungi", "Add"),
        Key::RemoveConfirm => (
            "Rimuovere {0} voci? L'archivio viene riscritto e sostituito solo dopo la verifica.",
            "Remove {0} entries? The archive is rewritten and replaced only after verification.",
        ),
        Key::RemoveRun => ("Rimuovi voci", "Remove entries"),
        Key::PreviewTitle => ("Anteprima: {0}", "Preview: {0}"),
        Key::ThemeLight => ("Chiaro", "Light"),
        Key::ThemeDark => ("Scuro", "Dark"),
        Key::AboutTitle => ("Informazioni su ZipCraft", "About ZipCraft"),
        Key::AboutBody => (
            "Gestore di archivi indipendente e senza connessioni di rete: nessuna telemetria, nessun invio di file.",
            "Independent archive manager with no network connections: no telemetry, no file uploads.",
        ),
        Key::AboutNotAffiliated => (
            "Progetto indipendente: non è un prodotto ufficiale né approvato da UCS Labs o ArtCraft.",
            "Independent project: not an official product of, nor endorsed by, UCS Labs or ArtCraft.",
        ),
        Key::AboutLicence => ("Licenza a scelta tra MIT e Apache-2.0.", "Licensed under MIT or Apache-2.0, at your option."),
        Key::ShortcutsTitle => ("Scorciatoie", "Shortcuts"),
        Key::PathPlaceholder => ("percorso…", "path…"),
        Key::Remove => ("Togli", "Remove"),
        Key::UnavailableBusy => ("Attendi la fine dell'operazione in corso", "Wait for the current operation to finish"),
        Key::UnavailableNoArchive => ("Apri prima un archivio", "Open an archive first"),
        Key::UnavailableReadOnly => ("Formato in sola lettura", "Read-only format"),
        Key::UnavailableNothingSelected => ("Seleziona almeno una voce", "Select at least one entry"),
        Key::UnavailableNeedsSingleFile => ("Seleziona un solo file", "Select a single file"),
        Key::Up => ("Su", "Up"),
    }
}
