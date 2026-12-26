# Procedura di prova / Test procedure

Use only **fictitious files** (never personal or association data).
Usate solo **file fittizi** (mai dati personali o dell'associazione).

## Italiano (20 minuti)

1. Annotate sistema operativo e versione (es. Pop!_OS 24.04, Windows 11 23H2) e
   il pacchetto usato (`.deb`, AppImage, `.exe`).
2. Create una cartella `prova` con: un file di testo, una sottocartella con un
   file dal nome accentato (`città.txt`) e un file grande qualsiasi (> 50 MB).
3. Avviate ZipCraft. Controllate che l'interfaccia sia in italiano; cambiate in
   *English* e tornate a *Italiano* dal menu Lingua.
4. **Nuovo archivio…** (Ctrl+N): aggiungete la cartella `prova`, formato ZIP,
   livello 9, destinazione `prova.zip`, **Crea**. Ripetete con 7Z.
5. Aprite `prova.zip` (Ctrl+O). Esplorate la struttura a sinistra, usate il
   **Filtro** con `*.txt`, tornate su con **Su** (Backspace).
6. **Verifica** (Ctrl+T): deve comparire «Archivio integro».
7. Selezionate un file e **Estrai selezione…**; poi **Estrai tutto…** in una
   nuova cartella. Confrontate i file estratti con gli originali.
8. Ripetete l'estrazione nella stessa cartella: i file devono essere *saltati*.
9. **Anteprima** (Invio) di un file di testo.
10. **Aggiungi…** un file, poi selezionatelo e **Rimuovi** (Canc).
11. Create un ZIP con password; riapritelo, estraete: deve chiedere la password.
    Provate una password sbagliata.
12. Durante un'operazione lunga (file grande) premete **Annulla** (Esc).
13. Tema chiaro/scuro; usate solo la tastiera (Tab, frecce, Spazio, Invio).
14. Riga di comando: `zipcraft-cli --lang it test prova.zip` e
    `zipcraft-cli extract prova.zip -d uscita`.
15. Formati in sola lettura (facoltativo): aprite un'immagine ISO qualsiasi
    non personale (per esempio l'ISO di installazione di una distribuzione) e
    un pacchetto `.deb` (per esempio `zipcraft_*.deb`): devono comparire le
    voci; estraete un file e controllate che si apra.
16. Linux, `.deb` installato: `man zipcraft-cli` e `man zipcraft` devono
    aprire le pagine di manuale.

Segnalate: passo, risultato atteso, risultato ottenuto, eventuale messaggio.

## English (20 minutes)

1. Note the operating system and version (e.g. Ubuntu 24.04, Windows 10 22H2)
   and the package used (`.deb`, AppImage, `.exe`).
2. Create a folder `test` with: a text file, a sub-folder with an accented file
   name (`città.txt`) and any large file (> 50 MB).
3. Start ZipCraft. Switch the Language menu to *English* and back.
4. **New archive…** (Ctrl+N): add the `test` folder, ZIP, level 9, destination
   `test.zip`, **Create**. Repeat with 7Z.
5. Open `test.zip` (Ctrl+O). Browse the structure, use the **Filter** with
   `*.txt`, go back with **Up** (Backspace).
6. **Test** (Ctrl+T): "Archive OK" must appear.
7. Select one file and **Extract selection…**; then **Extract all…** into a new
   folder. Compare the extracted files with the originals.
8. Extract again into the same folder: files must be *skipped*.
9. **Preview** (Enter) a text file.
10. **Add…** a file, then select it and **Remove** (Del).
11. Create a password-protected ZIP; reopen and extract: you must be asked for
    the password. Try a wrong one.
12. During a long operation (large file) press **Cancel** (Esc).
13. Light/dark theme; operate with the keyboard only (Tab, arrows, Space, Enter).
14. Command line: `zipcraft-cli test test.zip` and
    `zipcraft-cli extract test.zip -d out`.
15. Read-only formats (optional): open any non-personal ISO image (for
    example a distribution's installation ISO) and a `.deb` package (for
    example `zipcraft_*.deb`): the entries must be listed; extract one file and
    check that it opens.
16. Linux with the `.deb` installed: `man zipcraft-cli` and `man zipcraft`
    must show the manual pages.

Report: step, expected result, actual result, any message shown.
