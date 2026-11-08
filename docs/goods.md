# Tavarat yhdeksi (suunnitelma 8.11.2026)

## Miksi

w1:n sessioissa 1286–1295 oli 7 646 päiväkutsua. Niistä 1 112 (14,5 %) oli
tavaran siirtoa paikasta toiseen: withdraw 441, stash 326, deposit 308 ja
pickup 37. Nämä epäonnistuvat eniten: withdraw 31 %, stash 32 %, deposit 13 %.
Kutsut tulevat usein putkeen samaa verbiä tavara kerrallaan (withdraw→withdraw 58,
stash→stash 64, deposit→deposit 56).

Hahmon tavara voi olla neljässä paikassa: repussa (`inventory`, `coins`),
kotirakennuksen kätkössä (`Building.stash`), arkussa kansan kotipaikalla
(`Character.chest`) ja kansan varastossa (`Faction.stockpile`, `treasury`).
Lisäksi tavaraa voi olla kojulla. Moottori on vuosien mittaan paikannut
verbejä yksi kerrallaan niin, että koti käy repusta: craft (`consume_from`, Bennet
session 849), lahja (`hand_out`, Grist 492) ja huuto (`hawk`, Beard 1122). Lisäksi
siirtelyä estetään säännöillä: `Mind.stashed`, `Mind.stocked`, "you carry
none of it and stored it earlier", "you moved N coins the other way within
the last few hours". Paikkojen määrä on siis juurisyy, ja paikkaukset
kasaantuvat.

Mitä hahmot `why`-kentän mukaan tavoittelevat siirroillaan:
- **paino matkaa varten:** "free hands for the apiary", "too much wood and
  stone to lug on a long march"
- **myynti:** "the caravan buys from my pack, not my stall" (otti 16 lankkua
  kotoa)
- **kirjanpito:** "the seven wheat belong in the common store", "keep my
  private five untouched"
- **ruoka tielle:** "two fish will bring my pack to the three food needed"
- **varkaus omilta:** "a little pilfering is just the cost…". Tämä on
  oikea valinta, ja se säilyy.

## Periaate

**Hahmolla on yhdet omat tavarat.** Kotipaikalla reppu, koti ja arkku ovat
sama kasa, ja kaikki verbit ottavat siitä. Reppu merkitsee vain kotoa
lähdettäessä, ja moottori pakkaa sen. Kansan varasto pysyy erillään, koska
oman ja yhteisen raja on pelin sisältöä: lahjoittaminen, kavallus,
varkaus, neuvosto ja maine.

## Vaiheet

### 1. Kaikki verbit ottavat omista tavaroista

Yksi funktio, `take_own(world, cid, bag)`: ensin reppu, sitten kotipaikalla koti ja
arkku. Kaikki verbit, jotka nyt katsovat pelkkää reppua (`char_has` ja
`char_take` verbeissä `begin` ja `settle`), käyttävät tätä ja `own_goods`ia: sell,
give, deliver, offer, settle, karavaanin osto, coat, dice ja bait. Huudon oma
paikkaus `hawk`issa poistuu, koska yleinen sääntö kattaa sen.

Tämän jälkeen `stash take`, ja `withdraw` omaa käyttöä varten, ei
kotipaikalla anna mitään, mitä ei saisi muutenkin.

### 2. Moottori pakkaa ja purkaa repun

- **Lähtiessä kotipaikalta** (move, explore tai seuraaminen) reppuun jää:
  käytössä olevat varusteet (ase, panssari, ammattien työkalut), kolikot,
  ruoka ja vesi tielle (nykyinen `road_food` laajenee omiin tavaroihin) sekä
  tavarat, jotka joku määränpäässä on tilannut tai joista on sovittu (tilaukset,
  toimitukset, avoimet tarjoukset). Lisäksi move saa valinnaisen argumentin
  `carry`, jolla malli nimeää muun mukaan otettavan (myytävät lankut
  karavaanille, lahja). Kaikki muu jää kotiin. Reppua ei pakata yhdellä
  kutsulla ja siirretä toisella.
- **Kotiin tullessa** reppu tyhjenee kotiin tai arkkuun, paitsi varusteet,
  kolikot ja muutama ruoka.
- Painoraja pysyy, joten kantaminen keräysretkillä on yhä peliä. Raja vain
  ei enää pakota siirtelemään tavaraa kotona.

### 3. Kansan varasto: deposit ja withdraw jäävät, mutta vain sosiaalisina tekoina

- `deposit` = annan kansalle. `withdraw` = otan kansalta. Kumpikin ottaa
  useita tavaroita yhdellä kutsulla, kuten nytkin.
- Craft ja lahja ottavat jo varastosta kotipaikalla. Withdraw on siis
  tarpeen vasta, kun yhteistä tavaraa viedään muualle tai otetaan omaksi.
  Kavallus pysyy tekona.
- Muutos lisää yhden riskin: jos kotiin palaava tavara menee automaattisesti
  hahmon omaksi, kansan varasto voi näivettyä, kun 308 depositia putoaa.
  Siksi purku noudattaa yön asennetta (päätös B), ja varastoon kulkevaa
  tavaraa seurataan.

### 4. Poistetaan se, mikä jää turhaksi

- `stash` jää vain kolikoille (päätös A). Tavaroiden put ja take hoituvat vaiheiden 1–2 kautta.
- `Mind.stashed` ja siihen liittyvät estosäännöt poistuvat. `Mind.stocked`
  jää vain varaston deposit/withdraw-heilumisen estoon, jos sitä vielä tarvitaan.
- Yön sääntöteksti kotikätkön ja arkun eroista lyhenee: "At home your
  pack, home and chest are one; leaving, you take your gear, coins, food and
  what is owed where you go."
- Viewerin wiki (`viewer/rules.md`) päivitetään samassa commitissa.

## Tila ja migraatio

Kentät pysyvät: `inventory`, `chest` ja `Building.stash` ovat yhä fyysisiä
paikkoja (koti voi palaa ja sen voi ryöstää, `creatures.rs:191`, `wyrm.rs:837`).
Muuttuu vain se, kuka tavaraa siirtää. Poistetut `Mind`-kentät jäävät
serden ohittamina pois, joten migraatiota ei tarvita.

## Mittaus (live-replay, ei baseline-labia)

- **Lähtötaso** on jo mitattu (sessiot 1286–1295): logistiikkaa 14,5 % päiväkutsuista,
  withdraw 31 % ja stash 32 % epäonnistuu, sleep/rest 8,8 %, move 6,2 %.
- **Ennen liveä:** skriptattu ajo (`--brain scripted --ticks 48`) ja testi
  säännölle "kotipaikalla myynti ja lahja ottavat kodista". Lisäksi
  `hollowmark ask` live-varmuuskopioilla kohdista, joissa hahmo valitsi
  withdraw, stash tai deposit: mitä hän valitsee uudesta valikosta, ja onko
  se tekemistä eikä odottamista. Päiväpromptin mediaani vanhalla ja uudella.
- **Livessä,** 10 session jälkeen `health`: logistiikan osuus ja
  epäonnistumiset, päiväkutsut tickiä kohden, varastoon kulkeva tavara
  kansoittain, craftit ja kaupat.

## Käyttäjän päätökset (8.11.2026)

- **A. Kolikot: kotikätkö säilyy.** Kolikkoja voi yhä jättää kotiin turvaan.
  Kotipaikalla moottori käyttää ne kuin kukkarosta, mutta kolikoiden
  piilottaminen ja haku jäävät valinnaksi (stashin ainoa jäljelle jäävä käyttö,
  `stash` vain kolikoille).
- **B. Saalis kotiin: yön valinta.** Yö valitsee asenteen "tuon saaliin
  itselleni / kansalle / puoliksi" (`Character.share`, serden oletuksena oma).
  Moottori purkaa repun sen mukaan, kuten patrolissa. Ahneus kallistaa sitä
  kuten muitakin vikoja (kiinteä vaikutus, ei kielto). Pelaaja voi asettaa
  sen kortilta, MCP:stä ja postilaatikosta, sivuston ja MCP:n pariteetin mukaan.

## Seuraavaksi samalla mallilla

Uni ja lepo (8,8 % päiväkutsuista, 0 % epäonnistuu): väsynyt hahmo nukkuu
yöllä ilman kutsua, jos mitään ei tapahdu. Kulku (6,2 %): yksi päätös vie
perille asti, jos matkalla ei tapahdu mitään. Osto- ja antolistat
yhteen kutsuun (buy→buy 127, give→give 72).

## Tila 8.11.2026

Vaiheet 1–2 ja päätökset A–B rakennettu (`unpack`, `bring_out`, `kept_in_pack`, `provisions`,
`depart_keep` actions.rs:ssä; `Character.share`; move `carry`; session alussa kotona olevat
puretaan; syödään myös kodista ja arkusta; stash-optio vain kolikoille). Repussa pysyvät myös
aarteet ja uniikit esineet (lohikäärmeen kartta kysyy kädessä, maine ei laske koteja) sekä
käyttötavarat (`ItemDef.gear`: lamppu, paarit, lintu…).

Replay session 1296 tilasta, 12 kotona olevaa hahmoa, Luna 2× kumpikin: logistiikkavalinnat
3/24 → 2/24, Raivon "ota 100 kolikkoa tyhjästä kodista" korjattu kolikko-optiolla, prompti
204 155 → 204 127 merkkiä. Yöt (Sol, 4): kolme valitsi jaon (2 own, 1 people).
Skriptattu 48 h × 3: craft 79–105 → 87–91, epäonnistumiset +5, jano −11, nälkä +4.

Mittaus 10 session jälkeen (1297–1306 vs. 1286–1295): logistiikka 14,6 % → 10,8 % päiväkutsuista,
kaikki epäonnistumiset 10,0 % → 8,3 %, stash-kutsut vain kolikoita (60/60). Withdraw ennallaan:
5,4 % kutsuista, 29 % epäonnistuu (varastossa ei ole pyydettyä), ja joka kuudennen onnistuneen
jälkeen tuli suoraan craft, joka ottaa varastosta muutenkin.

Vaiheet 3–4 rakennettu 8.11.: lähtiessä `carry` ja määränpään tilaukset otetaan omien jälkeen kansan
varastosta (withdraw, näkyy tapahtumana); withdraw-optio on "as your own"; `stash` vain kolikoille
(tavarat hylätään, kolikoiden estosäännöt ja `Mind.stashed` jäävät, koska ne osuivat yhä: Jaquki,
Will, Nick). Replay 50 tallennetusta withdraw→craft-promptista Lunalla: uusi teksti 7/50 vs. 9/50
withdraw (kohinaa); hyöty tulee mekaniikasta. Seuraavaksi mitataan withdraw-osuus ja varaston virta.
