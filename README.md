# bw2-decomp

<a href="https://recomplauncher.com"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

Analisi e reimplementazione in Rust, non ufficiale, dei formati di **Black & White 2** (Lionhead Studios, 2005).

L'obiettivo è un motore nuovo e nativo per macOS e Windows, che usi i dati di una copia del gioco posseduta dall'utente. Il progetto è in **beta**: la storia si gioca isola per isola, ma mancano molte parti del gioco e la partita non si salva.

## Scarica la beta

[Versioni da scaricare](https://github.com/MatteoRama02/bw2-decomp/releases): `.dmg` per Mac (Apple Silicon e Intel) e, per Windows a 64 bit, uno `.zip` con `bw2-decomp.exe` (nella beta 1 l'`.exe` è da solo). Serve una copia installata del gioco: al primo avvio il programma chiede la cartella che contiene `Data` e `Scripts`.

I programmi non sono firmati con un certificato a pagamento, quindi al primo avvio vanno sbloccati:

- **Mac**: Impostazioni di Sistema → Privacy e sicurezza → «Apri comunque».
- **Windows**: nella finestra di SmartScreen, «Ulteriori informazioni» → «Esegui comunque».

Dopo la beta 1 ogni versione contiene anche `recomplauncher.json`, con cui [RecompLauncher](https://recomplauncher.com) e i launcher compatibili chiedono la cartella del gioco e avviano la partita. Chi usa altri strumenti può passarla con `--game CARTELLA`.

Per cominciare da un'altra isola premi Ctrl (o Cmd) con 1, 2, 3, 4, 6, 7, 8 o 9; con 0 vai all'isola 11, l'ultima. Se il programma si chiude da solo, [apri una segnalazione](https://github.com/MatteoRama02/bw2-decomp/issues) e allega `errore.txt`, che sta in `~/Library/Application Support/bw2-decomp` su Mac e in `%APPDATA%\bw2-decomp` su Windows. Non allegare file del gioco.

## Stato

![Avanzamento: animazioni, suoni e testi 100%, modelli 99,6%, chiamate degli script coperte 91,0%, funzioni riscritte 26,3%, fisica, regole e IA 0%](docs/progress.svg)

Le prime quattro barre contano i dati del gioco che si riescono a leggere. Le «chiamate coperte» sono i punti degli script che usano una funzione già riscritta, a volte ancora in forma approssimata. Non misurano quanto manca a un gioco completo: fisica, regole e IA sono la parte più grande e non sono iniziate.

| Parte | Stato |
|---|---|
| Lettura e scrittura degli script `.chl` (LHVM v12) | Funziona |
| Disassemblatore degli script | Funziona |
| Macchina virtuale che esegue gli script | Funziona |
| Funzioni del gioco chiamate dagli script | Tutte con nome; 291 realizzate su 1.106 (telecamera, dissolvenze, timer, personaggi, creature, consiglieri, dialoghi, musica, suoni, effetti e mano) |
| Scene del gioco nel visualizzatore | Telecamera, persone, animali e oggetti; musica, voci, suoni e parte degli effetti visivi. Gli eserciti combattono con spade e archi e si fermano davanti alle mura; le catapulte le abbattono |
| Effetti visivi | 4.042 schede lette. Dei 58 effetti che gli script chiamano per nome, 38 disegnati per intero, 18 in parte, 2 no |
| Archivio `Everything.stuff`: elenco ed estrazione | Funziona |
| Terreni `.ter`: quote, livelli di colore, livello del mare | Funziona |
| Modelli `.bwm`, statici e con scheletro | 819 su 822 leggibili |
| Animazioni `.al` | 37 librerie, 1.204 animazioni, tutte leggibili |
| Consiglieri `.csk` e `.abn` | Modello, scheletro e 243 animazioni dei due consiglieri, in scena mentre parlano |
| Creature `.csk` e `.cbn` | Modelli, scheletri e 2.423 animazioni di scimmia, mucca, tigre, lupo, leone e gorilla. Le comandano gli script e chi gioca, con il guinzaglio: l'IA non c'è, e mancano pelo e cambi di peso e muscoli |
| Visualizzatore 3D: isole, alberi e oggetti con nome | Funziona, con texture del terreno, città, mura, campi e rocce; mancano pochi oggetti |
| Banche di suoni `.lug` | 29 banche, 11.146 campioni, tutti leggibili |
| Testi `bw2text.bin` | 14.890 testi, collegati agli script e alle voci |
| Caratteri `.fnt` e `.met` | Letti tutti, usati per i sottotitoli |
| Mano divina | Articolata, con le animazioni originali. Afferra, posa e lancia alberi, rocce, arredi, persone e animali, che urtano edifici, mura e altri oggetti. Nulla si rompe ancora |
| Tutorial giocabili | I primi due dell'isola 1, «Tutorial raccolta oggetti» e «Tutorial sui cittadini»: pergamene, obiettivi, consigli, tributi e quattro mestieri. Mancano i filmati |
| Lezione con la creatura | Giocabile sull'isola 3 con scimmia, mucca, lupo e leone: guinzaglio, campo, roccia, premio o punizione. Mancano i filmati |
| Missioni giocabili | Le tre pergamene d'argento dell'isola 1: «Sasso in giardino», «Cascata dei Nomadi» e «I Nomadi» |
| Partita | Dall'isola 1, nell'ordine originale. La pergamena d'oro porta all'isola 2, che si gioca fino alla fuga; poi si arriva alla 3, dove si gioca tutto il tutorial della città: cibo, Discepoli, case e popolazione. Non si salva |
| Scelta della creatura | Giocabile, dalle presentazioni dei consiglieri alla conferma. Manca il filmato iniziale |
| Suoni d'ambiente, musica dinamica | Da fare |
| Fisica completa, regole di gioco, IA della creatura | Da fare |

Verificato sui 10 file `.chl` del disco europeo: 380.191 istruzioni e 1.196 script, riscritti identici all'originale byte per byte. Letti senza errori anche i 10 terreni e l'indice dei 3.928 file dell'archivio.

Test e lint passano su macOS (Apple Silicon). Su Windows GitHub compila il programma ed esegue i test e il comando `--version`; una partita vera non è ancora stata provata.

## Uso

Serve [Rust](https://rustup.rs) stabile.

```sh
cargo build --release

# Comincia la partita: cerca il gioco, o chiede dove si trova
./target/release/bw2-viewer

# Controlla uno o più script e la riscrittura byte per byte
./target/release/bw2-tools check percorso/Land1.chl

# Produce un listato leggibile
./target/release/bw2-tools disasm percorso/Land1.chl Land1.txt

# Prova uno script senza grafica, oppure tutti quelli senza parametri
./target/release/bw2-tools run percorso/Land1.chl

# Elenca o estrae i file dell'archivio il cui nome contiene un testo
./target/release/bw2-tools list percorso/Everything.stuff
./target/release/bw2-tools extract percorso/Everything.stuff textures uscita/

# Riassume uno o più modelli estratti
./target/release/bw2-tools model uscita/data/art/models/m_tree_palm.bwm

# Elenca le animazioni, che si trovano in Data/Art/binary_anim_libs
./target/release/bw2-tools animations percorso/bear.al

# Esplora un'isola in 3D
./target/release/bw2-viewer percorso/Land1.ter

# Guarda una scena: l'arrivo sulla quarta isola
./target/release/bw2-viewer percorso/Land4.ter --play percorso/Land4.chl Land4Intro

# Alcune scene contano su oggetti preparati da altri script: si indicano prima
./target/release/bw2-viewer percorso/Land4.ter --play percorso/Land4.chl NO_Setup,NO_Intro
```

Gli script `.chl` si trovano in `Scripts/BW2`, l'archivio in `Data` e i terreni in `Data/landscape/BW2`, nella cartella del gioco installato.

Nel visualizzatore: WASD per muoversi, Q ed E per scendere e salire, Maiusc per accelerare, Esc due volte per uscire. Trascinando il terreno ci si sposta, con il tasto centrale o destro si gira attorno al punto indicato e la rotellina avvicina e allontana, come nel gioco. Tenendo premuto su un albero, una roccia, una persona o un animale la mano lo afferra: con la mano ferma lo posa, in movimento lo lancia. I tasti da F1 a F6 aprono i menu della Barra strumenti, quando il gioco la mostra. Usa Metal su macOS e Direct3D 12 o Vulkan su Windows.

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
4. Script ad avvio automatico, per posizione nel file.
5. Script: nome, file sorgente, tipo, offset delle variabili, locali, ingresso, parametri, id.
6. Blocco dati con le stringhe.
7. Tabella di 512 riferimenti, più un contatore.
8. Valori delle variabili globali.

`RUN` indica gli script per posizione nel file, a partire da 1, e non per identificativo. I salti con accesso 1 vanno all'indietro e cedono il turno; `SLEEP` conta 10 turni al secondo; la pila tiene 31 valori.

La semantica viene dai gestori di `ScriptLibraryR.dll`. Come controprova, la profondità della pila deve tornare in ogni punto del codice: su 795 script distinti non ci sono contraddizioni.

Punti aperti: l'opcode 47 compare 91 volte ma non ha nome né gestore nella libreria. Chiude i cicli con contatore; che non ceda il turno è un'ipotesi.

Nomi, argomenti e risultati delle funzioni native vengono dalla documentazione della comunità, [openblack/bw2-modding](https://github.com/openblack/bw2-modding). Il bilancio della pila la conferma in modo indipendente: di 354 funzioni determinabili dagli script ne differiscono tre (15, 46 e 852), corrette in `natives.rs`. Cosa fa ogni funzione non è invece documentato: `bw2-world` lo ricostruisce da come la usano gli script. Curve della telecamera e durata delle battute sono quindi approssimazioni.

Assi e campo visivo sono invece misurati. I file `Data/HandDemo/*.hnd` registrano come si usa la mano, un fotogramma ogni 124 byte: posizione della mano, puntatore sullo schermo, posizione e mira della telecamera. Confrontandoli si vede che il gioco usa assi sinistrorsi (guardando verso z, x sta a destra) e che i 70 gradi normali sono il campo visivo verticale: nelle cinque registrazioni in cui la mano segue bene il puntatore a telecamera ferma, la scala orizzontale misurata sta fra 0,92 e 1,07, contro 1,07 atteso su 4:3 e 1,43 se fossero orizzontali.

## Archivio e terreni

`Everything.stuff` contiene i file uno dopo l'altro. Gli ultimi 4 byte danno l'offset dell'indice, fatto di record da 268 byte: nome (256), offset, dimensione, data Unix.

I `.ter` sono contenitori `LiOnHeAd`: blocchi con nome (32 byte), dimensione e contenuto. Le quote sono interi a 16 bit su una griglia 1024×1024, con passo 2,5 e fattore 0,03125: sono la metà dei valori scritti nell'intestazione, ma solo così gli oggetti delle mappe poggiano sulla terraferma. Le mappe sono compresse con un RLE in cui due elementi uguali di fila sono seguiti dalla lunghezza totale della sequenza.

Ogni livello ha texture di dettaglio, matrice di proiezione, colore e peso per cella. Il livello 0 è la base, gli altri si sovrappongono secondo il peso.

I `.bwe` sono testo: un comando per riga, per esempio `CREATE_TREE` con posizione, specie, rotazione in radianti e scala. In `CREATE_NAMED_FEATURE` rotazione e scala sono invece in millesimi, come in `CREATE_BUILDING`, dove il nono argomento è l'avanzamento dei lavori.

La tabella fra nomi come `GREEK_ABODE_A` e i modelli non è in un file leggibile: `names.rs` la ricostruisce dai nomi dei file, quindi qualche abbinamento può essere sbagliato.

I `.wal` contengono un blocco `Wall{gruppo}_{da}_{a}` per ogni tratto di mura: numero di punti e coordinate. Le porte sono due `CREATE_WALL_BUILDING` che si indicano a vicenda nell'ultimo argomento; quello prima è la rotazione. In `CREATE_FIELD` il quinto argomento è il lato del campo.

I `.bwm` contengono un solo blocco `MODEL`: intestazione, materiali (448 byte), mesh (220), gruppi di triangoli (32), dichiarazione dei vertici (136), poi vertici e indici a 16 bit. Negli alberi la prima mesh è quella dettagliata, la seconda quella leggera, l'ultima l'ombra. La versione 5 è uguale alla 6, ma senza la dichiarazione dei vertici.

I modelli di tipo 3 hanno anche uno scheletro. I vertici sono divisi in nove flussi (posizione, normale e UV; quattro indici d'osso; quattro pesi) e i triangoli sono in strisce.

## Animazioni

Un `.al` contiene uno scheletro (nome e genitore di ogni osso) e le sue animazioni. Il primo fotogramma ha rotazioni e spostamenti completi; i successivi solo quelli che cambiano, a 16 bit: tre componenti del quaternione, e spostamenti rispetto al primo fotogramma. Ogni trasformazione è relativa all'osso genitore, ma espressa nello spazio del modello: a riposo è l'identità e si applica direttamente ai vertici.

La corrispondenza fra i numeri dei personaggi negli script e i modelli è in `cast.rs`, ricostruita dai nomi. Gli indigeni usano per ora i modelli greci e Black Annis quello di un'altra donna. Gli oggetti ricevono il modello dallo script stesso (`OVERRIDE_MESH_WITH_STRING`) o da un numero, che `cast.rs` abbina solo quando l'uso negli script lo rende chiaro. Velocità della camminata e appoggio al terreno sono approssimazioni.

## Consiglieri

Il consigliere buono e il cattivo hanno formati propri. Il `.csk` contiene la figura in due versioni, per schede video diverse, divisa in strisce di triangoli; ogni gruppo di strisce elenca le sue ossa, al massimo 27 nella prima versione, che è quella usata qui. L'immagine contiene mezza figura e l'altra metà la ripete a specchio: le coordinate vanno raddoppiate e ripiegate. L'`.abn` contiene lo scheletro a riposo e le animazioni, nello stesso formato degli `.al`; qui però le trasformazioni sono intere e relative al padre, e le ossa sono riflesse rispetto ai fotogrammi: alla radice y e z si scambiano. È lo stesso per la mano e per le creature.

`advspec1.txt` elenca le scene recitate, che gli script chiamano per posizione. Il nome contiene i numeri delle battute, e i testi dicono chi parla. Posizione, misura e gesti generici fuori dalle scene sono scelti a occhio quando lo script non li indica. Le labbra non si muovono con la voce nelle battute semplici.

## Creature

Un `.cbn` è un `.abn` con due numeri in più all'inizio. Nelle camminate la radice avanza davvero: il programma toglie quello spostamento e ne ricava la velocità a cui i piedi non scivolano. `ctrspec29.txt` elenca le animazioni, che gli script chiamano per posizione (`THING_PLAY_ANIM`); non tutte le specie le hanno tutte.

`SET_CREATURE_VARIALBE_OVER_TIME` cambia quattro caratteristiche, riconosciute dalle battute che le accompagnano: 0 l'indole, 1 il peso, 2 la forza, 3 la crescita. Si vedono la crescita e l'indole, che sfuma la pelle verso quella buona o cattiva. L'altezza va da 4,05 a 11,55 metri: sono valori di `GameBalanceCreature.txt`, interpretati così perché tornano con le inquadrature. La statura minore di lupo, leone e tigre e la velocità con cui si girano sono a occhio.

La scena in cui si sceglie la creatura, con i percorsi dei propri file:

```sh
cargo run --release -p bw2-viewer -- Data/landscape/BW2/Land1.ter --play Scripts/BW2/Land1.chl Land1CreatureSelectionNew
```

### Guinzaglio, premi e punizioni

La lezione dell'isola 3 si gioca per intero, con lo script originale:

```sh
./target/release/bw2-viewer percorso/Land3.ter --play percorso/Land3.chl \
  MyCreature=@1/1141/1537.5/0.3,Land3Globals,Land3CreatureTutorial
```

`MyCreature=@SPECIE/X/Z/CRESCITA` mette nel recinto la creatura che nel gioco arriva dall'isola precedente: 0 scimmia, 1 mucca, 3 lupo, 4 leone. Clicca la pergamena d'oro e segui i consiglieri:

- un clic sulla creatura, o il tasto L, prende il guinzaglio; L lo lascia;
- con il guinzaglio in mano un clic a terra la fa camminare, uno su un campo la fa mangiare, uno su una persona gliela fa raccogliere, un doppio clic su una roccia o un albero la lega;
- tenendo premuto su di lei, un movimento lento è una carezza e uno rapido uno schiaffo. Alla fine della lezione è questo a decidere se mangia il cittadino o lo rimette a terra.

`CREATURE_DO_ACTION` indica le azioni con un numero. Sono dedotte da ciò che dicono i consiglieri: 48 mangia dal campo, 264 raccoglie, 49 posa, 9 mangia chi ha in mano, 15 e 159 dorme. Le altre non fanno nulla e restano nell'elenco delle funzioni mancanti. Il secondo valore di `GAME_THING_CLICKED` chiede un doppio clic. Sono scelti a occhio le velocità che distinguono carezza e schiaffo, l'istante in cui la mano afferra, quanto raccolto mangia e l'aspetto del guinzaglio. La creatura non impara ancora nulla da premi e punizioni, il guinzaglio non la trattiene, e scuotere la mano non annulla un ordine.

## Audio e testi

Le musiche sono file Ogg Vorbis e gli script le chiamano per nome. Un `.lug` contiene campioni WAV interi, a 16 bit oppure MPEG livello 2 per le voci, seguiti da una tabella (652 byte per campione) e dai nomi con cui il gioco li chiama; un nome può avere più varianti.

`bw2text.bin` ha 14.890 record da 21 byte: chiave, nome, testo, testo alternativo e chi parla. Gli script indicano una battuta con la sua posizione nella tabella, uguale in tutte le lingue. Il nome della battuta è anche quello della voce registrata.

Il visualizzatore cerca musiche, banche e testi in tutta la cartella del gioco, e mostra le battute come sottotitoli, con il carattere originale. Volumi, attenuazione con la distanza e forza della vibrazione della telecamera sono approssimazioni.

I caratteri sono alti 80 pixel. Il `.met` ha un record da 28 byte per segno: codice, larghezza, spazi prima e dopo, posizione nel `.fnt`. I disegni sono tratti alternati vuoti e pieni, un byte per lunghezza; 255 annuncia una lunghezza a 16 bit.

I file `.cue` segnano istanti delle musiche in millesimi di secondo: gli script li usano per andare a tempo.

```sh
# Registra su file quello che si sente in una scena
./target/release/bw2-viewer percorso/Land8.ter --play percorso/Land8.chl OB_GratefulBaron 40 scena.wav
```

## Tutorial giocabili

La lezione sulla telecamera si gioca per intero, subito dopo la scelta della creatura:

```sh
cargo run --release -p bw2-viewer -- Data/landscape/BW2/Land1.ter --play Scripts/BW2/Land1.chl Land1Tutorial
```

I consiglieri mostrano ogni comando con le registrazioni originali della mano, poi tocca a chi gioca: spostarsi, girare, inclinare, avvicinarsi. Chi sbaglia direzione viene riportato indietro. `SET_INTERFACE_INTERACTION` permette un movimento alla volta; il significato dei suoi numeri è ricavato da ciò che ogni esercizio insegna. Velocità di rotazione e zoom, e quanto movimento fa scattare i conteggi, sono scelti a occhio.

```sh
./target/release/bw2-viewer percorso/Land1.ter --play percorso/Land1.chl Land1PickupTutorial,Land1VillagerTutorial
```

Sono gli script originali. Nel primo clicca la pergamena di bronzo, poi porta le cinque rocce fuori dal cerchio rosso. Finito quello, al villaggio compare la seconda pergamena: prendi un uomo alla volta e lascialo su una zona evidenziata per farne un contadino, un taglialegna, un costruttore o un procreatore. Obiettivi e tributi sono in alto a sinistra, i consigli hanno voce e sottotitoli. Gli obiettivi risultano raggiunti quando gli script portano a 1 il loro valore: è dedotto dall'uso, come i nomi degli effetti numero 306 (il suo cerchio coincide con l'area controllata dallo script) e 325, meno sicuro.

Gli script cercano case, alberi e campi dell'isola (`CALL_NEAR`) e da allora li comandano: il campo si abbassa con il raccolto, l'albero tagliato cade, la casa sale dal terreno man mano che procede il lavoro. La porta è il punto `bws_ep_door` dentro il modello; gli attrezzi seguono l'osso `Weapon` dello scheletro, e quale numero sia quale attrezzo è dedotto dall'animazione che lo accompagna. Il modo in cui la casa cresce e la misura dei mucchi di cibo e legno sono scelti a occhio. Finiti i lavori, il consigliere continua ogni tanto a dire di raccogliere il cittadino: lo script lo prevede anche per chi è già rientrato in casa, ma non sappiamo se nell'originale si sentisse.

Lo stesso si può provare senza finestra: ogni mossa ha un istante, il punto in cui premere e, se serve, quello in cui lasciare.

```sh
./target/release/bw2-viewer percorso/Land1.ter --play percorso/Land1.chl Land1PickupTutorial \
  --moves '3:968.6,1508.9 45:967.3,1521.8>975,1552' 50 prova.png
```

Una mossa con `>>` lancia invece di posare, e `~` davanti al punto prende la persona più vicina. `d` davanti al punto è un doppio clic, `m` un clic sulla propria creatura e `m0.3/2` la strofina per due secondi a 0,3 radianti al secondo.

## Partita

Scrivi `partita` al posto dello script e l'isola comincia dal principio:

```sh
./target/release/bw2-viewer percorso/Land1.ter --play percorso/Land1.chl partita
```

Le tappe arrivano nell'ordine originale: scelta della creatura, tutorial, pergamene d'argento. Clicca due volte la pergamena d'oro in cima alla montagna, la seconda per confermare, e si passa all'isola 2. I file della nuova isola vengono cercati accanto a quelli della prima. Viaggiano la specie, la crescita e l'indole della creatura, insieme ai dati che gli script chiedono di conservare. Chiudendo la finestra la partita si perde.

Sull'isola 2 si gioca tutta la fuga dagli Aztechi, e si può cominciare da lì con `Land2.ter`, `Land2.chl` e `partita`:

1. porta sul Portale cinque cittadini dalle mura;
2. poi altri cinque dal villaggio in fiamme;
3. clicca il recinto e lascia rotolare i barili;
4. prendi il bastone in fiamme e avvicinalo alle cinque balle di fieno.

Dopo il secondo vulcano si passa all'isola 3, con la creatura che dorme nel recinto. Aztechi e Greci si battono fra le case. Il vulcano è incompleto.

Sull'isola 3 (`Land3.ter`, `Land3.chl`) si segue il tutorial della città:

1. clicca la pergamena d'oro nel campo;
2. tieni premuto su un campo finché il grano in mano basta, poi lascialo sul Magazzino (servono 200 unità);
3. lascia tre adulti nel campo: diventano contadini;
4. porta alberi al Magazzino fino a 800 unità di legno;
5. lascia tre adulti accanto a un albero: diventano taglialegna;
6. clicca la pergamena accanto al Centro città per il giro delle statue;
7. trascina la casa che gira sul Centro città, poi clicca di nuovo dove vuoi posarla (scuoti la mano per annullare);
8. lascia un albero sul cantiere, poi posa altre undici case, prendendo la pianta anche da quelle già finite;
9. lascia tre adulti presso un cantiere: diventano costruttori. Tenendo premuto su un cantiere costruisce la mano, con il legno del Magazzino;
10. lascia tre adulti accanto a una persona dell'altro sesso: diventano procreatori, e la città cresce fino a 75 abitanti;
11. clicca la pergamena vicino al Centro città per il tutorial della Barra strumenti: aprila con il martello in basso a sinistra, premi F4 e compra il Tempio;
12. dal menu Costruzione prendi il Tempio e clicca dove posarlo, poi porta al Magazzino le rocce minerarie della miniera (servono 3.000 unità di legno e 1.500 di minerale);
13. finito il Tempio, gli abitanti di un villaggio vicino si mettono in viaggio: quando si fermano al confine, prendi la loro bandiera e lasciala vicino al Centro città per accoglierli;
14. clicca la nuova pergamena vicino al Centro città per il tutorial sui soldati: compra l'Armeria, posala e costruiscila come il Tempio, e porta altro minerale al Magazzino;
15. clicca la bandiera sulla torre dell'Armeria e poi la zona evidenziata: gli abitanti vanno ad armarsi e formano un plotone. Per farlo più grande tieni premuto dove vuoi radunarlo e trascina lontano: il numero di uomini si legge in alto;
16. clicca la bandiera sopra il plotone e poi dove mandarlo; se è il Centro di un'altra città, i soldati la conquistano. Lasciata su un'Armeria, la bandiera congeda il plotone; lasciata sulla bandiera di un altro plotone della stessa arma, li unisce;
17. clicca la pergamena degli obiettivi e apri il loro menu dalla Barra strumenti;
18. completa il tutorial sulla Creatura e conquista gli altri villaggi, difesi da tre bande di predoni più robusti delle reclute (conviene più di un plotone): compare la pergamena d'oro per partire. Cliccala due volte e comincia l'isola 4.

Il tutorial sull'ora è facoltativo.

Sull'isola 4 (`Land4.ter`, `Land4.chl`) i Norreni hanno un esercito: si allenano, pattugliano e, quando altri villaggi si uniscono a noi, conquistano quelli vicini e poi attaccano. Si vince prendendo la loro capitale; due clic sulla pergamena d'oro portano all'isola 6. Per attaccare un plotone si clicca la sua zona con la propria bandiera in mano.

Sull'isola 6 (`Land6.ter`, `Land6.chl`) la capitale giapponese costruisce e recluta guidata dagli script originali: segue le piante previste nella mappa e cerca di avere più case ed edifici di noi. Si vince prendendola; poi la pergamena d'oro porta all'isola 7. In una partita simulata dall'inizio sono bastati quattro plotoni reclutati e gli arcieri che si hanno già: la capitale è caduta dopo circa 20 minuti. I Giapponesi non costruiscono ancora mura, campi e decorazioni.

L'isola 7 (`Land7.ter`, `Land7.chl`) si vince prendendo la capitale; due clic sulla pergamena d'oro portano all'isola 8. In una partita simulata dall'inizio la capitale è caduta dopo circa 47 minuti: servono molte ville e genitori, poi tre ondate di soldati per abbattere le catapulte e passare le porte una alla volta.

L'isola 8 (`Land8.ter`, `Land8.chl`) ha due capitali giapponesi, da prendere entrambe; poi la pergamena d'oro porta all'isola 9. Gli script guidano il loro esercito: un gruppo d'assalto di 80 uomini stacca gli esploratori, si accampa e attacca. In una partita simulata dall'inizio la città di guerra è caduta dopo circa 42 minuti e la capitale dopo 55, con una città di 600 abitanti e quattro plotoni da 110 uomini. Nel frattempo il nemico si era ripreso la prima: agli script basta averle conquistate tutte e due. Mancano i miracoli del nemico, la sua Meraviglia, il fuoco e buona parte delle missioni secondarie. L'isola 9 si carica soltanto.

L'isola 9 (`Land9.ter`, `Land9.chl`) si vince prendendo la capitale azteca; due clic sulla pergamena d'oro portano alla 11, l'ultima: la 10 ha una mappa ma non gli script. In una partita simulata dall'inizio la capitale è caduta dopo circa 48 minuti. Gli Aztechi si regolano sui posti letto della nostra città: oltre 60, 100 e 150 mandano le bande che pattugliano vicino a casa, oltre 250 comincia l'assedio. Conviene quindi schierare i primi plotoni accanto al Centro città prima di costruire molte ville; poi bastano quattro plotoni, 310 uomini in tutto, in marcia verso la capitale. Persone, alberi ed edifici possono prendere fuoco: lo decidono gli script, le palle di fuoco e le pozze di lava, che scottano ma non si vedono ancora. Danni e distanze del fuoco sono scelti a occhio.

L'isola 11 (`Land11.ter`, `Land11.chl`) è l'ultima, e con lei il gioco arriva alla fine: presa la capitale azteca partono i festeggiamenti, e due clic sulla pergamena d'oro portano al filmato conclusivo. Questo finale è provato con soldati aggiunti apposta: vincerla dall'inizio resta da fare. Prima della vittoria gli Aztechi assediano la città con plotoni e catapulte e preparano il Miracolo epico; poi i Norreni e più tardi i Giapponesi mandano rinforzi. Mancano il vulcano, che ora passa senza effetti, e i titoli di coda. Dopo il filmato gli script caricano di nuovo l'isola 4. Le scene recitate dai due consiglieri hanno ora le pause fra una battuta e l'altra: nei file c'è solo la durata totale, e il silenzio è diviso in parti uguali.

Le catapulte tirano massi contro mura, porte, edifici e soldati. Un pezzo di muro abbattuto lascia un varco da cui si passa. Chi gioca le costruisce con la bandiera dell'Officina, poi posa la bandiera della catapulta sul bersaglio. Portata, tempo di carica e dispersione vengono da `GameBalanceArmy.txt`, con le colonne riconosciute dai valori. Prezzo, danni e resistenza sono scelti a occhio, e il significato di alcuni ordini degli script è dedotto dall'uso. I soldati la attaccano quando la vedono o se la loro bandiera viene posata lì; da troppo vicino non riesce a colpirli. Per provarne una: `#catapulta=X/Z` nell'elenco degli script.

Attacco, difesa, salute, portata, avvistamento e vittime per salire di livello vengono da `GameBalanceArmy.txt`. Le colonne non hanno nome: sono riconosciute dai valori. Ritmo dei colpi e danni sono scelti a occhio. I plotoni girano attorno alle mura e passano dalle porte. Le aprono e le chiudono gli script, come nell'originale: i Norreni le chiudono quando un nostro plotone si avvicina. Una porta chiusa si può sfondare: 40 uomini ci mettono circa 15 secondi, una durata scelta a occhio. Un clic apre o chiude le proprie. Abitanti e creatura attraversano ancora i muri. L'Armeria degli arcieri si compra fra i Tributi; le frecce scavalcano le mura e sono disegnate più grandi del vero. La città principale di chi gioca per ora non si può perdere.

Per provare senza rifare le isole precedenti si può schierare un plotone fra gli script di partenza: `#plotone=TIPO/X/Z/UOMINI`, con i tipi numerati come negli script (60 Greci, 80 Norreni, 100 scheletri, 101 predoni; +10 per gli arcieri).

I Discepoli lavorano da soli e portano il raccolto al Magazzino. Il costo delle case viene dalle tabelle del gioco (`Data/Balance`); le altre quantità, i tempi, le distanze e il raggio dell'influenza sono scelti a occhio. Chi viene lasciato accanto alle rocce minerarie diventa minatore: la quantità di ogni giacimento è quella della mappa e si esaurisce, salvo in quelli senza fondo. Il numero del mestiere è dedotto, perché nessuno script lo usa. I campi e gli alberi non si esauriscono, gli abitanti non mangiano. I bambini nati in città diventano adulti dopo quasi tre minuti: l'età è quella delle tabelle, la durata di un anno è scelta a occhio. Un cantiere cresce dal basso invece di usare le maschere originali. Quanto è maestosa una città si calcola dai valori degli edifici nelle tabelle, ma la formula è un'ipotesi: decide quando gli altri villaggi vogliono trasferirsi da noi.

La Barra strumenti usa disegni, testi e prezzi originali; la disposizione è ricostruita. I tasti da F1 a F6 aprono i menu Costruzione, Statistiche, Creatura, Tributi, Miracoli e Obiettivi. Creatura e Miracoli sono vuoti, i sottomenu mancano. Si comprano e si costruiscono case ed edifici, ma per ora quelli diversi da case e Magazzino non hanno effetto sulla città. Tutto il resto (mura, porte, campi, miracoli, eserciti, decorazioni) si vede ma non è in vendita.

Il sole sorge alle 3 e tramonta alle 21, come dicono gli script; di notte ci sono luna e stelle. Trascinando il cielo si sceglie l'ora: verso destra più tardi, verso sinistra prima. Lasciando il tasto il sole si sposta. Il giorno dura 40 minuti e la notte 10, come indica `SET_DAY_LENGTH` nei file delle isole (10 e 10 sulle prime due). I colori sono scelti a occhio; quelli dei cieli dei miracoli vengono dai file `.sky` del gioco, interpretati dai valori. Nuvole, ombre e luci delle finestre mancano.

Un doppio clic a terra avvicina la telecamera a quel punto; la distanza a cui si ferma è scelta a occhio.

## Missioni giocabili

Sono le tre pergamene d'argento dell'isola 1, sempre con gli script originali. Nel gioco si sbloccano andando avanti; per cominciare da una sola si imposta la variabile che l'attiva, scrivendo `NOME=VALORE` prima dello script.

```sh
# Sasso in giardino: porta via la roccia, oppure lanciala sulla casa o sull'uomo
./target/release/bw2-viewer percorso/Land1.ter --play percorso/Land1.chl L1_DisplayRockManScroll=1,Land1RockMan

# Cascata dei Nomadi: colpisci la frana con una roccia
./target/release/bw2-viewer percorso/Land1.ter --play percorso/Land1.chl L1_DiscipleTutorialComplete=1,EL_BlockageExists=1,EL_MountainWaterfalls,EL_ThrowChallenge

# I Nomadi: porta i cinque dispersi nell'altra valle
./target/release/bw2-viewer percorso/Land1.ter --play percorso/Land1.chl L1_ShowEloi=1,EL_Challenge
```

Gli script chiedono che cosa ha toccato un oggetto lanciato, se un edificio è rovinato e se una persona è ancora viva. Quanto dev'essere forte un colpo per ferire o rovinare è scelto a occhio, e una casa rovinata per ora non cambia aspetto. Il finale cambia se la roccia finisce sulla casa o sull'uomo, e lo recitano i consiglieri. Il cerchio che segna la frana manca, perché non sappiamo a quale effetto corrisponda il numero 302.

## Mano divina

Il modello è quello articolato del gioco (`bhand.csk`, con le 30 ossa e le 48 animazioni di `bhand.hbn`): indica, si prepara a prendere, stringe, posa, ripianta e lancia. Le pose di presa vanno dalla mano aperta al pugno, e qui la misura dell'oggetto decide quale mostrare. I punti in cui le dita toccano l'oggetto sono scelti a occhio. Le versioni buona e cattiva della pelle non sono ancora usate. Chi viene preso usa le animazioni originali `a_p_alive_in_hand_loop`, `a_p_thrown` e `a_p_landing_from_thrown`. Un albero posato con calma si ripianta, in acqua galleggia.

Gli urti contro edifici e mura usano i triangoli dei modelli; fra oggetti mobili forme semplificate. Un colpo abbastanza forte sradica un albero o travolge una persona. Gravità, rimbalzo, attrito, pesi e forza del lancio sono scelti a occhio. Gli script sanno che cosa la mano indica, tiene o ha cliccato, e possono vietare di prendere un oggetto.

```sh
# Prova senza finestra: lancia l'oggetto più vicino al punto X Z e fotografa dopo 3 secondi
./target/release/bw2-viewer percorso/Land3.ter --hand 1060 1625 3 lancio.png
```

## Effetti visivi

`VisualEffectBinary.bin` contiene 4.042 schede. Dopo versione, impronta e numero di schede c'è una tabella da 16 byte per scheda (impronta, nome, numero di valori, posizione); ogni valore occupa 21 byte: impronta, nome, valore come testo, poi lo stesso valore come decimale, intero e byte. L'estensione del nome dice il tipo:

| Tipo | Cosa descrive | Disegnato |
|---|---|---|
| `.ves` | L'effetto completo: elenco delle parti | Sì |
| `.vep` | Particelle: fuoco, fumo, scintille | Sì, tranne le distorsioni |
| `.veb` | Un rettangolo: bagliori, fasci di luce | Sì, tranne le distorsioni |
| `.vek` | Passaggio graduale fra più schede | Sì |
| `.vem`, `.vel`, `.vet`, `.vei` | Modelli, scie, nastri, luci | Non ancora |

Il significato dei parametri è dedotto da nomi, valori e texture: movimento e dimensioni somigliano all'originale, ma non sono verificati. Gli script chiamano altri effetti per numero; la tabella che li collega ai nomi non è nei file leggibili, quindi quelli mancano.

```sh
# Guarda uno o più effetti da vicino, nel punto X Z della mappa, dopo 3 secondi
./target/release/bw2-viewer percorso/Land3.ter --effects gp_s_hay_fire.ves,gp_s_steam.ves 1087 1645 3 effetti.png
```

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

Il codice è distribuito con licenza [GPL-3.0](LICENSE). Le librerie usate hanno le proprie licenze, raccolte in `LICENZE-LIBRERIE.txt` accanto a ogni versione.

Progetto indipendente, non affiliato a Lionhead Studios, Electronic Arts o Microsoft. Black & White è un marchio dei rispettivi proprietari. Il repository non contiene file del gioco: serve una copia originale.
