# bw2-decomp

Analisi e reimplementazione in Rust, non ufficiale, dei formati di **Black & White 2** (Lionhead Studios, 2005).

L'obiettivo è un motore nuovo e nativo per macOS e Windows, che usi i dati di una copia del gioco posseduta dall'utente. **Oggi il gioco non è giocabile con questo progetto**: è completo solo il primo tassello, il formato degli script.

## Stato

| Parte | Stato |
|---|---|
| Lettura e scrittura degli script `.chl` (LHVM v12) | Funziona |
| Disassemblatore degli script | Funziona |
| Macchina virtuale che esegue gli script | Da fare |
| Nomi e comportamento delle funzioni native | Da fare |
| Archivio `Everything.stuff`, modelli, texture, terreni, audio | Da fare |
| Rendering, fisica, IA della creatura | Da fare |

Verificato sui 10 file `.chl` del disco europeo: 380.191 istruzioni e 1.196 script, riscritti identici all'originale byte per byte.

Test e lint passano su macOS (Apple Silicon). Per Windows è stata verificata la compilazione del codice (`cargo check`), non ancora l'esecuzione.

## Uso

Serve [Rust](https://rustup.rs) stabile.

```sh
cargo build --release

# Controlla uno o più script e la riscrittura byte per byte
./target/release/bw2-tools check percorso/Land1.chl

# Produce un listato leggibile
./target/release/bw2-tools disasm percorso/Land1.chl Land1.txt
```

I file `.chl` si trovano nella cartella `Scripts/BW2` del gioco installato.

Per usare solo la libreria:

```rust
let program = bw2_script::Program::parse(&std::fs::read("Land1.chl")?)?;
println!("{} script", program.scripts.len());
```

## Il formato `.chl`

Interi a 32 bit little-endian, stringhe terminate da zero. Le sezioni sono in quest'ordine:

1. Firma `LHVM` e versione (`12`).
2. Nomi delle variabili globali.
3. Istruzioni da 20 byte: opcode, accesso, tipo, operando, riga del sorgente.
4. Identificatori degli script ad avvio automatico.
5. Script: nome, file sorgente, tipo, offset delle variabili, locali, ingresso, parametri, id.
6. Blocco dati con le stringhe.
7. Tabella di 512 riferimenti, più un contatore.
8. Valori delle variabili globali.

Punti aperti: l'opcode 47 compare 91 volte ma non ha nome né gestore nella libreria degli script, e le funzioni native sono note solo per numero.

## Perché non è una decompilazione completa

L'eseguibile sul disco è cifrato da SafeDisc. Il progetto non aggira quella protezione e non usa eseguibili modificati. Il formato degli script è stato ricavato da `ScriptLibraryR.dll`, che non è cifrata. Le parti che stanno nell'eseguibile andranno riscritte osservando dati e comportamento del gioco.

## Contribuire

Prima di proporre una modifica:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Non allegare file del gioco, codice decompilato, seriali o crack, né nelle modifiche né nelle segnalazioni.

## Note legali

Progetto indipendente, non affiliato a Lionhead Studios, Electronic Arts o Microsoft. Black & White è un marchio dei rispettivi proprietari. Il repository non contiene file del gioco: serve una copia originale.
