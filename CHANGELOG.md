# Registro delle modifiche

Tutte le modifiche rilevanti di Room Survey (già Rilievo Vani) sono annotate qui.
Formato: [Keep a Changelog](https://keepachangelog.com/it/1.1.0/).
Numerazione: [Semantic Versioning](https://semver.org/lang/it/) —
`0.x.y` indica una versione iniziale, ancora in fase di test.

Le note di ogni release su GitHub vengono prese automaticamente dalla sezione
della versione corrispondente. Scrivi le novità sotto **[Non rilasciato]**:
lo script `scripts/release.ps1` le sposta nella nuova versione al momento
del rilascio.

## [Non rilasciato]

## [0.19.3] - 2026-12-28

> Richiede **Open CAD Studio v2026.53** (Plugin API 108): con le versioni
> precedenti questa versione non si carica.

### Modificato
- Compilato per **Open CAD Studio v2026.53** (Plugin API 108). Nessun cambiamento
  nelle funzioni del plugin.

## [0.19.2] - 2026-12-21

> Richiede **Open CAD Studio v2026.52** (Plugin API 81): con le versioni
> precedenti questa versione non si carica.

### Modificato
- Compilato per **Open CAD Studio v2026.52** (Plugin API 81). Nessun cambiamento
  nelle funzioni del plugin.

## [0.19.1] - 2026-12-19

### Corretto

- Il plugin.toml pubblicato con la release riporta anche rustc_version, acadrust_source e wire_schema della compilazione, come chiede il Plugin Manager di Open CAD Studio.

## [0.19.0] - 2026-12-14

> Richiede **Open CAD Studio v2026.51** (Plugin API 66): con le versioni
> precedenti questa versione non si carica.

### Aggiunto
- **Doppio clic su un vano rilevato**: apre subito «Modifica misure» di quel
  calcolo.
- **Menu del tasto destro** sui vani rilevati: Modifica misure, Porte e
  finestre, Libretto misure.
- **Stile dei testi e colori** nelle opzioni del rilievo, scelti dal disegno:
  lo stile di numeri, quote scritte e misure, e i colori dei layer
  RILIEVO_CORRETTO e RILIEVO_QUOTE (dati di nuovo a ogni Calcola).
- **Misure col mouse dalla riga di comando** (opzione «Misure col mouse:
  scrivi il valore»): clic su un lato, si scrive il numero e Invio, anche come
  espressione (=2*4); `?` apre la finestrella, Invio da solo salta il lato, un
  clic passa a un altro lato. La finestrella resta il modo predefinito.
- Suggerimenti al passaggio del mouse sulle opzioni e sui pulsanti della
  finestra delle misure; testi d'esempio nelle caselle vuote di diagonali,
  vincoli, altezze e spessori dei muri esterni.

### Modificato
- Il campo del file del libretto (CSV) è attivo solo quando «Salva libretto
  (CSV)» è spuntato.
- Compilato per **Open CAD Studio v2026.51** (Plugin API 66).

### Licenze
- Ogni release allega `THIRD_PARTY_LICENSES.txt`, con le licenze e gli avvisi
  delle librerie open source contenute nel plugin compilato (generato con
  cargo-about da `about.toml` e `licenses/about.hbs`).
- Riga `SPDX-License-Identifier: GPL-3.0-only` in cima a ogni sorgente.
- Autore indicato nei README e in Cargo.toml (`authors`), senza diciture di
  copyright.
- I README spiegano meglio la licenza: GPL-3.0-only come `ocs_plugin_api`
  (Open CAD Studio è GPL-3.0-or-later).

## [0.18.0] - 2026-12-07

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Misure salvate nel disegno**: a ogni Calcola le misure scritte, quello che il
  calcolo ha disegnato e l'ultimo libretto vengono salvati dentro il DWG
  (dizionario `RILIEVO_VANI`). Riaprendo il disegno, anche dopo aver chiuso Open
  CAD Studio, «Modifica misure» e «Libretto misure» funzionano ancora. Con più
  disegni aperti ognuno tiene le sue misure.
- **Scheda «Vano rilevato»**: selezionando un vano già calcolato compare una
  scheda della barra multifunzione con Modifica misure, Porte e finestre e
  Libretto misure. «Modifica misure» ora riapre il calcolo del vano selezionato
  (senza selezione, l'ultimo calcolo).
- **Schema con gli scarti colorati** nella finestra del risultato: i vani
  calcolati con ogni misura in verde (scarto entro metà tolleranza), arancione
  (entro la tolleranza) o rosso (oltre, con nome e scarto), per vedere subito
  quale misura riprendere.
- **Tabella delle superfici** sul disegno, sotto la tabella degli scarti:
  superficie netta, perimetro e, se si scrive l'altezza del vano (nuova casella in
  fondo a ogni vano), volume, con i totali. Gli stessi valori sono nella finestra
  del risultato e nel libretto CSV (perimetri ora in metri). Si toglie con
  l'opzione «Tabella superfici».

### Modificato
- Manuali PDF nelle 23 lingue: nuovi paragrafi «Lo schema del risultato» e
  «Superfici, perimetri e volumi», e «Modificare le misure» aggiornato.

## [0.17.2] - 2026-12-07

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- Compilato per **Open CAD Studio v2026.49** (API dei plugin 46): Open CAD
  Studio carica solo i plugin compilati con la sua stessa versione dei tipi del
  disegno, quindi la 0.17.1 non va con la v2026.49. Serve Open CAD Studio
  v2026.49 o successiva. Nessun cambiamento nelle funzioni del plugin.
- La scheda della barra multifunzione ora si chiama **Rilievo**, nella lingua di
  Open CAD Studio, invece di «Room Survey».

## [0.17.1] - 2026-12-03

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Manuali di rilievo** (PDF in 23 lingue, anche quelli dentro il plugin,
  `RV_MANUALE`): nuovo paragrafo «Modificare le misure» (0.16.0), testi delle
  misure col mouse alti il 10 % (minimo 4 cm) e nuovo flusso di «Spessori
  tramezze» con la selezione delle due linee e la distanza misurata (0.17.0).

## [0.17.0] - 2026-12-03

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Spessori tramezze** (`RV_TRAMEZZE`): ora si selezionano due linee, prima il
  lato del vano da spostare (verde), poi la linea di fronte che resta ferma
  (arancione: il lato di un altro vano o una linea qualunque del disegno); poi
  si scrive la distanza misurata tra le due. La prima diventa parallela alla
  seconda, a quella distanza. Se le due linee sono a più di 20° tra loro il
  programma chiede un'altra seconda linea; Invio torna alla prima.

## [0.16.0] - 2026-12-03

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Modifica misure** (`RV_MODIFICA`): dopo il calcolo, il pulsante «◂ Modifica
  misure» nella finestra del risultato (e il nuovo pulsante sulla barra) riapre la
  finestra delle misure dell'ultimo calcolo con tutto quello che era stato scritto.
  Al nuovo Calcola il risultato precedente di quei vani (vani corretti, numeri,
  quote, diagonali, porte e finestre, tabella) viene cancellato e ridisegnato, in
  un solo passo annullabile con Ctrl+Z. Lo stesso vale rilanciando «Vani: numeri,
  lettere e misure» sugli stessi vani.

### Modificato
- **Misure col mouse**: i testi delle misure scritte sul disegno sono alti la metà
  di prima (10 % del lato misurato più corto, minimo 4 cm).

## [0.15.1] - 2026-12-01

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Misure col mouse** tradotte in tutte le 23 lingue di Open CAD Studio (prima
  16 lingue mostravano i nuovi testi in inglese).
- **Manuali** aggiornati in tutte le 23 lingue: nuovi paragrafi su vani sul filo
  interno e tramezze, misure col mouse, testi degli spessori fuori dal perimetro
  e linee dei muri chiuse negli spigoli.

## [0.15.0] - 2026-12-01

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Spessori tramezze** (pulsante nuovo, `RV_TRAMEZZE`): si clicca il lato del
  vano da spostare e si scrive lo spessore della tramezza; il lato diventa
  parallelo a quello del vano accanto, che resta fermo. Le tramezze restano sul
  disegno (layer `RILIEVO_TRAMEZZE`) e la finestra delle misure le usa come muri
  tra i due vani, con lo spessore già scritto.
- **Vani sul filo interno dei muri**: alla fine di «Spessori muri esterni» i
  lati dei vani vicini e paralleli alla faccia interna dei muri vengono portati
  su di essa.
- **Misure col mouse** (pulsante 🖱 nella finestra delle misure): i lati dei vani
  e le diagonali proposte compaiono in marrone; un clic su un segmento apre una
  finestrella per la sua misura. Il segmento misurato diventa verde e la misura
  viene scritta a metà segmento, alta il 20% del segmento misurato più corto
  (minimo 8 cm), sul layer provvisorio `RILIEVO_PROVV_MISURE`. Un clic vicino a
  uno spigolo traccia una diagonale in più fino a un altro spigolo, sul layer
  provvisorio `RILIEVO_PROVV_DIAGONALI`. Invio torna alla finestra delle misure
  con i valori compilati; Invio o Esc cancellano i testi e le linee provvisorie.

### Modificato
- **Spessore muri esterni**: i testi con lo spessore ora stanno fuori dal
  perimetro, a metà di ogni lato, mentre le linee restano verso l'interno.
  Le linee della faccia interna dei muri si chiudono negli spigoli come con un
  raccordo di raggio zero: ognuna arriva fino alla linea del muro accanto, o al
  lato del perimetro quando quel lato non ha spessore.

## [0.14.2] - 2026-11-30

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- Compilato per **Open CAD Studio v2026.48** (API dei plugin 33): Open CAD
  Studio carica solo i plugin compilati con la sua stessa versione dei tipi del
  disegno, quindi la 0.14.1 non va con la v2026.48. Serve Open CAD Studio
  v2026.48 o successiva. Nessun cambiamento nelle funzioni del plugin.

## [0.14.1] - 2026-11-25

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- Compilato per **Open CAD Studio v2026.47** (API dei plugin 28): con la
  v2026.47 la 0.14.0 non si caricava («wire schema»). Serve Open CAD Studio
  v2026.47 o successiva.
- **Manuali PDF** nelle 23 lingue: nuovo paragrafo «Porte e finestre» nel
  capitolo 5, con figura e i passi del pulsante.

## [0.14.0] - 2026-11-18

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Porte e finestre** (nuovo pulsante tra «3. Vani» e «Libretto misure»,
  comando `RV_FORO`): apre porte e finestre nei muri del disegno finito. Si
  scelgono tipo, larghezza e altezza; si clicca lo spigolo da cui si misura
  (perimetro esterno o vano), il lato su cui sta il foro e si scrive la
  distanza. Il lato cliccato e la linea parallela dall'altra parte del muro
  vengono interrotti, la campitura si svuota nel foro, e su RILIEVO_APERTURE
  nascono il serramento e la quota «larghezza su altezza» in centimetri, fuori
  dal perimetro dell'edificio. Solo disegno: un vano interrotto non entra più
  nel calcolo.
- Il muro viene riconosciuto dalla sua altra faccia (offset dello spessore,
  vano o perimetro), anche senza vani disegnati.
- Le spallette partono perpendicolari al lato cliccato e arrivano alla faccia
  opposta anche quando non è parallela; anche quella linea viene interrotta.
- **Finestra**: telaio a filo della faccia interna del muro. **Porta**: solo il
  foro e, all'esterno, la linea della quota.
- Dopo ogni foro il comando termina: per il successivo si preme di nuovo il
  pulsante, che ripropone gli ultimi valori.
- Nuova voce «5. Porte e finestre nei muri» nella guida rapida, in tutte le
  23 lingue (traduzioni automatiche).

## [0.13.0] - 2026-11-18

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **23 lingue, le stesse di Open CAD Studio.** Oltre a italiano, inglese,
  spagnolo, francese, turco, portoghese e polacco, interfaccia, guida e
  messaggi sono ora anche in arabo, bulgaro, ceco, cinese semplificato e
  tradizionale, coreano, finlandese, giapponese, greco, hindi, lao,
  nederlandese, russo, tedesco, ungherese e vietnamita. La lingua segue quella
  di Open CAD Studio; `RV_LANG <codice>` (per esempio `RV_LANG de` o
  `RV_LANG zh-CN`) la forza, `RV_LANG AUTO` torna automatica.
- **Manuale PDF in tutte le 23 lingue** (pulsante *Manuale PDF*), con i
  disegni e l'esempio completo. Le versioni in arabo, hindi, lao, giapponese,
  coreano e cinese sono stampate con Chrome per comporre correttamente queste
  scritture.
- **Attenzione:** le nuove traduzioni sono **automatiche e non riviste da
  madrelingua**. I testi di riferimento restano italiano e inglese; le
  correzioni sono benvenute.

### Modificato
- Guida rapida e manuali aggiornati al funzionamento della 0.12: le linee degli
  spessori compaiono subito dopo OK e Invio elenca i lati dimenticati.
- Le traduzioni aggiuntive stanno in `i18n/<codice>.json` e vengono inserite
  nel plugin in fase di compilazione: una frase non tradotta ricade
  sull'inglese.

## [0.12.3] - 2026-11-18

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Spessori muri esterni**: appena si preme OK nella finestra dello spessore,
  la linea parallela e il valore di quel lato compaiono subito sul disegno
  (layer RILIEVO_PERIMETRO), senza aspettare Invio. Così si vede a colpo
  d'occhio quale lato manca.
- Alla fine (Invio) la finestra di riepilogo elenca i lati rimasti senza
  spessore, per esempio «E2–E3», e ricorda come completarli.

## [0.12.2] - 2026-11-16

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Spessori dei muri esterni più piccoli**: il valore scritto sul layer
  RILIEVO_PERIMETRO sta dentro il muro, allineato al lato, ed è alto al massimo
  il 60 % dello spessore. Prima era grande quanto il perimetro e copriva quote e
  lettere.
- **Dentro ogni vano solo il numero** anche dopo Calcola. Le superfici in m² sono
  nella finestra «Risultato del calcolo» (riga «Superfici») e nel libretto delle
  misure.
- **Quote sempre con i decimali**: 4,90 e 6,00 invece di 4,9 e 6.
- La finestra del risultato dice «polilinee dei vani aggiornate nel disegno»
  invece di «→ layer RILIEVO_CORRETTO», perché Calcola aggiorna direttamente i
  vani.

## [0.12.1] - 2026-11-16

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- **Spessori muri esterni**: cliccando un lato del perimetro non si apriva la
  finestra dello spessore. Open CAD Studio apre la finestra di un comando solo
  quando il comando parte o dopo una risposta, mai dopo un clic sul disegno: ora
  il clic fa ripartire il comando con la finestra del lato scelto. Dopo OK si
  continua a cliccare gli altri lati come prima.

## [0.12.0] - 2026-11-16

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Spessori muri esterni, lato per lato con linea offset e verso**: si clicca un
  lato del perimetro alla volta e la finestra chiede ogni volta lo **spessore** e il
  **verso** (menu «Verso il centro del perimetro» — predefinito — oppure «Verso
  l'esterno»). Alla fine (Invio) per ogni lato con spessore viene disegnata sul
  layer RILIEVO_PERIMETRO la **linea parallela al lato**, alla distanza indicata,
  oltre al valore scritto. L'anteprima mostra in verde i lati verso il centro e in
  azzurro quelli verso l'esterno.
- Un lato con verso «esterno» ha la linea disegnata, ma **non entra nel calcolo dei
  vani** (che usa solo spessori verso l'interno). Lo spessore verso l'esterno è
  scritto con il segno meno e viene riletto con il resto.

## [0.11.0] - 2026-11-16

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Nuova sequenza a tre pulsanti**, nell'ordine in cui si lavora:
  1. **Perimetro esterno** (facoltativo): si clicca la polilinea del perimetro
     rilevato e si preme Invio; Invio senza clic = nessun perimetro.
  2. **Spessori muri esterni**: si clicca il perimetro lato per lato e per ognuno
     si scrive lo spessore del muro verso l'interno. I lati con lo spessore
     diventano verdi; gli spessori restano scritti sul disegno (layer
     RILIEVO_PERIMETRO) e vengono riletti la volta successiva.
  3. **Vani: numeri, lettere e misure**: si selezionano i vani e si preme Invio;
     ogni vano riceve il suo numero (solo il numero) e gli spigoli le lettere, e
     si apre subito la finestra delle misure.
- **Una sola finestra delle misure**, divisa vano per vano dal vano 1
  all'ultimo, con un titolo per ogni vano e il suo stato; si scorre con la barra
  a destra. Sotto i vani: porte e finestre (pulsante «＋ Aggiungi porta o
  finestra»), muri pieni, altre misure tra vani e opzioni.
- **Calcola aggiorna il disegno da solo**: le polilinee dei vani prendono la
  forma calcolata (Ctrl+Z annulla), senza passare da «Applica al disegno».
- Tutto funziona anche senza perimetro esterno.
- Guida e manuali PDF (7 lingue) aggiornati alla nuova sequenza.

## [0.10.0] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Compilato per Open CAD Studio 2026.46** (Plugin API 23): con la 2026.46 la
  0.9.x non si caricava ("codec types of wire schema"), perché Open CAD Studio
  accetta solo plugin compilati con la sua stessa versione dei tipi del disegno.
  Da questa versione serve Open CAD Studio 2026.46.

## [0.9.9] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- **Misure e diagonali si chiudeva senza dire nulla dopo la scelta del perimetro**
  (e anche con *Continua senza perimetro fisso*): la selezione dei vani veniva
  avviata come un nuovo comando, e Open CAD Studio la chiudeva subito. Ora domanda
  sul perimetro, clic sul perimetro e selezione dei vani sono passi dello stesso
  comando. Il perimetro scelto resta evidenziato in arancione e non può essere
  preso come vano, nemmeno con una finestra di selezione.

## [0.9.8] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- **Chiusura di Open CAD Studio dopo il clic sul perimetro fisso**: la selezione
  dei vani partiva direttamente dal clic sul perimetro, che restava anche
  selezionato. Ora il perimetro viene deselezionato e una finestra conferma la
  scelta (*Perimetro scelto: N vertici*) prima di passare alla selezione dei vani
  con *Seleziona i vani*.

## [0.9.7] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Dentro ogni vano solo il numero**, in grassetto e alto il doppio delle lettere
  degli spigoli, al posto della scritta "Vano N". Le scritte delle versioni
  precedenti vengono riconosciute e sostituite.

## [0.9.6] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Manuale PDF: nuovo capitolo 7, esempio completo passo per passo** in tutte e
  sette le lingue: un appartamento di sette vani con facciata inclinata e angolo
  smussato, perimetro rilevato con la stazione totale, muri pieni con il retino e
  sei porte. Disegno di partenza, tabella di come ogni vano si collega, misure del
  vano 1, tabella delle porte e dieci passi dal rilievo al calcolo.

## [0.9.5] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Il perimetro fisso si sceglie prima dei vani**: avviando Misure e diagonali si
  apre subito una finestra a parte (*Continua senza perimetro fisso* / *Scegli il
  perimetro*); se lo scegli, lo clicchi sul disegno e solo dopo selezioni i vani. Il
  perimetro scelto non può essere preso per sbaglio come vano. Manuali aggiornati.

## [0.9.4] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Chiudendo Misure e diagonali senza calcolare**, una finestra chiede se cancellare
  dal disegno le lettere degli spigoli, i nomi dei vani e le linee di richiamo
  (*Sì, cancellale* / *No, lasciale*). La cancellazione si annulla con Ctrl+Z; le
  misure scritte restano in memoria.

## [0.9.3] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Domande in una finestra invece che nella riga di comando**: dopo la scelta dei
  vani in Misure e diagonali, la domanda sul perimetro fisso dell'edificio si apre
  in una finestra (*Continua senza perimetro fisso* oppure *Scegli il perimetro*).
- **Risultato del calcolo in una finestra**: alla fine del calcolo una finestra
  riassume quello che prima si leggeva solo nella riga di comando (vani ricalcolati,
  misure in più e σ₀, scarti oltre la tolleranza, misure insufficienti, quote non
  create, libretto salvato).

## [0.9.2] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- **Lettere vertici**: dopo la scelta dei vani e Invio le lettere vengono scritte
  subito, con l'altezza proposta (o l'ultima scelta). La finestrella dell'altezza
  si apre dopo e serve solo a cambiarla (*Riscrivi*) o a chiudere: se per qualche
  motivo non si apre o viene chiusa, le lettere restano comunque sul disegno.

## [0.9.1] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Manuali PDF aggiornati in tutte e sette le lingue**: nuove sezioni sul
  perimetro fisso rilevato con la stazione totale (con lo spessore dei muri esterni)
  e sui muri pieni tra vani riconosciuti dal retino, con lo spessore misurato nelle
  porte.

## [0.9.0] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Muri pieni tra vani riconosciuti dal retino**: dove nel disegno c'è un retino
  (tratteggio) tra due vani, il plugin trova da solo i due lati che si fronteggiano e
  li propone nella nuova pagina *Muri pieni tra vani* della finestra delle misure. Si
  scrive lo spessore misurato in una porta (se nello stesso muro c'è una porta comune
  con lo spessore, lo prende da lì): nel calcolo i due lati restano paralleli a
  quella distanza, così i vani si collegano senza dover misurare attraverso il muro.
  Si possono correggere le righe, aggiungerne o riconoscerle di nuovo dal retino.

## [0.8.3] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Misure e diagonali chiede subito il perimetro fisso dell'edificio**, dopo la
  scelta dei vani: si clicca la polilinea rilevata con la stazione totale, oppure si
  preme Invio per continuare senza (è facoltativo). Si può sempre aggiungere o
  togliere dopo dalla finestra delle misure.

### Corretto
- **Lettere vertici**: se la casella dell'altezza tornava vuota o illeggibile (per
  esempio con la virgola decimale), il comando finiva senza scrivere le lettere e
  senza dire nulla. Ora le scrive con l'altezza proposta.

## [0.8.2] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- **Lettere dei vertici invisibili**: il limite del 15% del lato più corto teneva
  conto anche di lati minuscoli (un doppio clic, un vertice ripetuto, una piccola
  risega disegnata per sbaglio) e rendeva le lettere microscopiche. Ora i lati più
  corti del 5% del lato più lungo del vano non contano, e le lettere non scendono
  mai sotto 1/400 del lato più lungo dei vani scelti.

## [0.8.1] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Nuovo nome: Room Survey** (prima Rilievo Vani), in tutte le lingue: Plugin
  Manager, guida, messaggi, libretto CSV e manuali PDF. Restano invariati l'id del
  plugin (`opencad.rilievovani`, così l'aggiornamento arriva sull'installazione
  esistente), i comandi `RV_…`, i layer `RILIEVO_…` dei disegni già fatti e il
  repository.

## [0.8.0] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Poligono esterno fisso** (perimetro rilevato con la stazione totale): nella
  finestra delle misure si sceglie *Poligono esterno fisso* e si clicca la sua
  polilinea chiusa. Il poligono non viene mai spostato né modificato.
- **Muri esterni**: si scrive lo spessore dei muri esterni (uno per tutti, oppure
  lato per lato) e il plugin propone i lati dei vani che corrono lungo il poligono
  esterno. Nel calcolo questi lati restano a quella distanza dal lato del poligono
  più vicino e parallelo (vincolo forte, con il suo scarto in tabella): i vani si
  posizionano da soli dentro l'edificio e servono meno diagonali (un vano d'angolo
  rettangolare con due lati sul perimetro non ne richiede).
- Nuova sezione nella guida (RV_GUIDE).

### Corretto
- Stato del vano nell'elenco: la congiunzione "e" era rimasta in inglese nelle
  lingue diverse dall'italiano.

## [0.7.1] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Lettere dei vertici mai più alte del 15% del lato più corto del vano più
  piccolo** (il vano di superficie minore tra quelli scelti). Vale per la proposta
  della finestrella, per l'altezza scelta a mano (se è più grande viene ridotta, con
  un messaggio) e per le lettere scritte dal calcolo.

## [0.7.0] - 2026-11-15

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Sette lingue**: oltre a italiano e inglese, interfaccia (barra multifunzione,
  finestre, messaggi, guida, libretto CSV) in **spagnolo, francese, turco,
  portoghese e polacco**. La lingua segue quella di Open CAD Studio (inglese per
  le altre); `RV_LANG IT|EN|ES|FR|TR|PT|PL|AUTO` la forza. Virgola decimale in
  tutte le lingue tranne l'inglese.
- **Manuale PDF tradotto** in tutte e sette le lingue: `RV_MANUALE` apre quello
  della lingua in uso (`docs/manual_<lingua>.pdf`). Il manuale è aggiornato alle
  lettere solo sul disegno e alla scelta della loro altezza.
- Tipo di porta/finestra e vincoli orizzontale/verticale riconosciuti in ogni
  lingua (porta, door, puerta, porte, kapı, drzwi …; yatay, poziomy, dikey, pionowy …).

### Modificato
- **Nome del vano (e superficie) sempre dentro il vano**, con un margine libero
  verso i lati: il testo si sposta nella parte del vano dove sta (per esempio nel
  braccio più largo di una L), si rimpicciolisce quanto serve e, nei vani lunghi
  e stretti come i corridoi, si scrive in verticale.
- **Lettere vertici chiede l'altezza delle lettere**, con una proposta calcolata
  sui vani: si possono rimpicciolire dove gli spigoli sono fitti. L'altezza scelta
  vale anche per i calcoli successivi; rieseguendo il comando le lettere vengono
  riscritte.

## [0.6.2] - 2026-11-14

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- Lettere illeggibili sulle piante con molti lati corti (riseghe, spallette,
  pilastri): l'altezza dei testi ora segue il lato tipico e non il più lungo, fino
  a 1/150 del lato maggiore.
- Sul disegno ogni spigolo porta solo la lettera (`B`), non più numero e lettera
  (`1B`): il numero è nel titolo del vano. Nelle finestre lo spigolo si scrive
  sempre `1B` (o solo `B` nella scheda del suo vano).

## [0.6.1] - 2026-11-14

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Scelta dei vani con la selezione multipla del CAD**: in *Misure e diagonali* e
  *Lettere vertici* i vani si selezionano con un clic sulla linea oppure con una
  finestra trascinata sopra tanti vani insieme. Quelli selezionati sono evidenziati
  dal CAD e contornati in verde finché non si preme Invio, così si distinguono da
  quelli non ancora scelti; Maiusc+clic ne toglie uno.
- Numerazione: i vani presi uno alla volta seguono l'ordine dei clic; quelli presi
  insieme con una finestra sono numerati dall'alto in basso e da sinistra a destra.
  Gli oggetti che non sono polilinee chiuse vengono ignorati.

## [0.6.0] - 2026-11-14

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- **Finestra delle misure rifatta, una scheda per vano.** *Misure e diagonali* apre
  un elenco dei vani con il loro stato (completo, con quante misure di controllo,
  oppure cosa manca) e dei collegamenti tra i vani. Si apre un vano alla volta: la
  sua scheda contiene solo i suoi lati, le sue diagonali e i suoi vincoli. A ogni
  OK l'elenco propone il vano successivo e, quando tutto è a posto, *Calcola*. La
  finestra resta piccola anche con molti vani.
- Nella scheda di un vano basta la lettera dello spigolo (`A`, `C`): il numero del
  vano viene aggiunto da solo.
- Le misure scritte restano memorizzate a ogni passaggio, anche chiudendo la
  finestra: rilanciando il comando sugli stessi vani si riparte da dove si era.
- Opzioni (testi, tolleranza, unità, quote, libretto…) in una scheda a parte.

### Aggiunto
- **Porte e finestre con un clic sul disegno**: dall'elenco, *Aggiungi porta o
  finestra*, poi un clic sul muro nel punto dove si trova. Tra due vani il plugin
  riconosce da solo i due lati (evidenziati in verde) e chiede solo la distanza
  dallo spigolo allo stipite nei due vani, la larghezza e lo **spessore del muro
  misurato nella porta**; la porta collega i due vani. Lo spigolo da cui si misura
  è quello più vicino al clic, e si può cambiare.
- Se della porta si conosce solo lo spessore del muro (senza la distanza nel
  secondo vano), i due vani vengono legati dallo spessore e la posizione lungo il
  muro è presa dal disegno.
- *Modifica o elimina porte e finestre* e *Altre misure tra vani (senza porta)*
  come voci dell'elenco.
- Manuale PDF e guida aggiornati al nuovo modo di lavorare.

## [0.5.1] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- Testi illeggibili quando il disegno a occhio è a una scala diversa dalle misure:
  altezza dei testi e tolleranza ora si adattano ai vani **calcolati** (e il
  plugin lo dice sulla riga di comando).
- I testi non vanno più a capo a ogni parola (la casella di testo era larga 10
  unità per impostazione predefinita).
- Tabella delle misure con colonne larghe quanto i numeri, per i caratteri larghi
  del CAD; lettere degli spigoli più distanziate.
- Niente quote sui lati cortissimi (riseghe di pochi centimetri) e niente misura
  scritta sulle diagonali corte: i valori sono comunque nella tabella.
- Con il calcolo completato dal disegno non compare più anche "Nessuna misura di
  controllo".

## [0.5.0] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Applica al disegno** (pulsante nel gruppo Vano, comando `RV_APPLICA`): dopo
  aver controllato il risultato, porta i vertici delle polilinee originali nella
  posizione calcolata. Restano le stesse polilinee (stesso layer, stesse
  proprietà); la copia su RILIEVO_CORRETTO viene tolta. Un solo passo di
  annullamento (Ctrl+Z).
- Nella pagina 2 della finestra, l'opzione *Modifica subito le polilinee
  originali* fa lo stesso a ogni calcolo, senza passare dalla copia.

## [0.4.0] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Calcolo anche con misure incomplete**: quando mobili o ostacoli impediscono
  alcune diagonali (o manca un collegamento), con l'opzione *completa la forma con
  gli angoli del disegno* (pagina 2, attiva di solito) il plugin prende dal disegno
  quello che manca — gli angoli degli spigoli e, tra vani già legati da qualche
  misura, la posizione relativa — con un peso basso, così dove ci sono misure vere
  vincono loro. Il risultato viene segnalato in rosso nella tabella, sulla riga di
  comando e nel libretto: le parti non misurate sono solo indicative.
- **Manuale di rilievo in PDF** (pulsante *Manuale PDF*, comando `RV_MANUALE`),
  incorporato nel plugin: come rilevare un appartamento intero, con disegni —
  eidotipo e numerazione dei vani, lati e diagonali, misura di controllo, mobili
  che ostacolano, porte comuni e spessori, porte e finestre, muri esterni, lettura
  degli scarti, valori indicativi e lista di controllo per il cantiere. Si trova
  anche in `docs/Manuale_rilievo.pdf`.

## [0.3.2] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Modificato
- Le misure si scrivono in **caselle** invece che in tabelle: la finestra si apre
  già alta quanto serve e non va più allargata con il mouse. I lati sono su una
  griglia di 4 per riga, con la lunghezza disegnata tra parentesi; diagonali,
  collegamenti e spessori su righe *Da – A – Misurata*, con alcune righe vuote per
  le misure in più. Lo stesso per vincoli, porte e finestre nella pagina 2. Le
  righe già compilate restano quando la finestra si riapre, con nuove righe vuote
  dopo.

## [0.3.1] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- Nella 0.3.0 la finestra delle misure era diventata troppo alta: Open CAD Studio
  la tagliava e la tabella dei lati compariva vuota. Ora la finestra è divisa in
  due pagine: **1/2 lati e diagonali**, poi con *Avanti* **2/2 vincoli, porte e
  finestre e opzioni**, da cui *Calcola* oppure *Indietro* (le misure scritte
  restano).

## [0.3.0] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Vincoli** (nuova tabella nella finestra delle misure): uno spigolo con il suo
  angolo (`C`, `90`; per uno spigolo rientrante vale anche `270`) oppure un lato
  orizzontale o verticale (`A-B`, `orizzontale`). Ogni vincolo vale una misura, può
  prendere il posto di una diagonale e riceve il suo scarto, così un angolo creduto
  retto che non lo è viene segnalato. Un lato orizzontale o verticale fissa anche la
  rotazione del vano sul foglio.
- **Porte e finestre** (nuova tabella): lato, tipo (porta, finestra, apertura),
  distanza dal primo spigolo del lato e larghezza. Vengono disegnate sul layer
  RILIEVO_APERTURE: stipiti, anta con l'apertura per le porte, doppia linea per le
  finestre, nome e larghezza. Scrivendo il lato al contrario (`C-B` invece di `B-C`)
  la distanza si misura dall'altro spigolo e la porta si apre dall'altra parte.
- **Porta comune tra due vani**: la stessa porta scritta nei due vani con lo stesso
  nome e lo spessore del muro collega da sola i due vani (stipiti affacciati, muro
  parallelo); non servono altre misure di collegamento. Il muro viene disegnato con
  le spallette.
- **Superficie dei vani sul disegno**, in m², sotto il nome del vano (o al centro se
  il vano è uno solo). Nuova scelta *Unità del disegno* (metri, centimetri,
  millimetri), proposta in base alla grandezza del disegno.
- Libretto delle misure: angoli in gradi, superfici in m², elenco di porte e
  finestre.
- Aiuto: nella sezione *Come misurare* spiegazioni su vincoli, porte e finestre e
  porta comune; la guida è aggiornata.

## [0.2.1] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Corretto
- Le lettere degli spigoli non si sovrappongono più quando gli spigoli sono vicini
  (riseghe, lati corti, smussi): ogni lettera cerca un posto libero dalle altre
  lettere, dalle linee del vano e dagli altri spigoli, e quando deve spostarsi è
  collegata al suo spigolo con una linea di richiamo. Vale sia per le lettere di
  lavoro sia per quelle del vano ricalcolato.
- Rieseguendo *Lettere vertici* le lettere vecchie (e i richiami) vengono
  sostituite invece di aggiungersi.

## [0.2.0] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Versione di prova.

### Aggiunto
- **Vani collegati**: in *Misure e diagonali* si possono cliccare più vani uno dopo
  l'altro (l'ordine dà il numero del vano). I vertici si chiamano 1A, 1B … 2A …;
  tutti i vani vengono ricalcolati insieme in un'unica compensazione ai minimi
  quadrati. Ogni vano collegato vuole almeno 3 misure di collegamento; i vani non
  collegati vengono calcolati ciascuno per conto suo. Vani disegnati a contatto
  (senza muro) condividono i vertici.
- **Spessori dei muri**: nella tabella *Diagonali, collegamenti e spessori* un lato
  (es. `1B-1C`) e un vertice dell'altro vano (es. `2A`) danno la distanza del vertice
  dalla parete. Anche le **misure attraverso le porte** (es. `1B` → `2D`) si scrivono
  lì. Nel disegno compaiono come linee con la loro misura.
- **Libretto delle misure** (`RV_LIBRETTO`, pulsante *Libretto misure*): salva
  l'ultimo calcolo in un file CSV per Excel o LibreOffice Calc, con misure,
  calcolate, scarti, σ₀, coordinate dei vertici, superfici e perimetri dei vani. Si
  può anche spuntare *Salva anche il libretto* nella finestra delle misure.
- **Aiuto in ogni finestra**: la finestra delle misure ha una sezione apribile
  *Come misurare* (lati, diagonali, controllo, vani collegati, spessori, unità) e
  una spiegazione sopra ogni tabella e opzione; i messaggi della riga di comando
  guidano passo passo nella scelta dei vani; gli errori dicono cosa correggere e la
  finestra si riapre con le misure già scritte.

### Modificato
- La guida (`RV_GUIDE`) comprende vani collegati e libretto, con l'avvertenza
  sull'uso hobbistico.

## [0.1.0] - 2026-11-13

> **Progetto hobbistico, realizzato per divertimento e non adatto a un uso
> professionale.** Fornito così com'è, senza garanzie: l'autore non si assume alcuna
> responsabilità per il suo uso né per i risultati. Prima versione di prova.

### Aggiunto
- **Misure e diagonali** (`RV_VANO`): si seleziona un vano disegnato a occhio come
  polilinea chiusa, si inseriscono lati e diagonali misurati e il vano viene
  ricalcolato con la forma vera, compensando ai minimi quadrati le misure in più,
  con scarti e σ₀.
- Diagonali proposte per ogni vano (n − 3, tutte interne, anche per vani a L).
- Risultato sul layer RILIEVO_CORRETTO; lettere, quote dei lati (stile RILIEVO),
  diagonali e tabella misure/scarti sul layer RILIEVO_QUOTE.
- **Lettere vertici** (`RV_ETICHETTE`) per preparare l'eidotipo.
- Guida (`RV_GUIDE`), interfaccia in italiano e inglese (`RV_LANG`).
