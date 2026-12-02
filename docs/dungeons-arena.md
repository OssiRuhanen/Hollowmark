# Luolastot ja areena (idea, 2.12.2026)

Ossin ideoita, ei toteutuksessa. Kirjattu, jotta ne löytyvät, kun season 1:n
jälkeen mietitään seuraavaa.

## 1. Luolastot: retki, johon kansa kokoaa porukan

**Idea.** Dungeon crawl -tyyppinen instanssi, johon kansan hahmot lähtevät
yhdessä.

**Mihin nojaa jo nyt:**
- `wyrmlair`: paikka ilman teitä, jonne mennään erikseen. Luolasto on samanlainen
  suljettu paikka, jonka suu on kartalla, ja sinne kuljetaan (ei teleporttia).
- Bands (muster, rally place, taistelevat yhtenä) kokoavat porukan.
- Ruututaistelu (`src/field.rs`) ja replay (`viewer/fight.js`).
- Affix-loot (`content/affixes.json`, `uniques.json`): rolled-tavaraa tippuu nyt
  tuskin lainkaan (lab 29.11.: 0 rolled droppia). Luolasto on luonteva lähde
  magic/rare-tavaralle, jolloin lootilla on paikka.

**Kevyt muoto:**
- Luolasto = sarja huoneita: ruututaistelu, ansa tai taitokoe (lockpicking,
  tracking, magery, mining...). Koko käynti ratkeaa yhdessä tickissä kuten
  taistelut nyt.
- Malli päättää sisään mentäessä (syvyys, perääntymisraja, mitä mukaan) ja yhdessä
  käännekohdassa (jatketaanko vai lähdetäänkö saaliin kanssa). Ei mallikutsua
  per huone.
- Huoneet, viholliset ja saalistaulut `content/dungeons.json`; moottorissa vain
  yleiset verbit (enter, press on, withdraw).
- Eri ammattien tarve (tankki, parantaja, tiirikoija, kantaja) tekee retkestä
  yhteistyötä; myös kahden kansan yhteisretki tai petos luolassa on mahdollinen.

**VALUES-huomio:** pelaaja on ääni, ei hallitsija. Pelaaja ei "lähetä faktiota"
vaan toivoo (aim, whisper, path), ja hahmot päättävät.

**Avoimet:** kuinka usein luolastot aukeavat (kiinteä aikataulu vai pysyvät),
kuolema luolassa (kaatunut jää, toiset voivat kantaa ulos?), kuinka paljon
lootia ilman että talous paisuu, miten replay näyttää usean huoneen retken.

## 2. Areena ja viikoittainen cup (Areena 5 -henkeen)

**Esikuva.** *Areena 5*, Seppo Suorsan suomalainen gladiaattorimanageri
(90-luku): oma gladiaattoritalli, divisioonat alimmasta ylimpään, varusteet,
loitsut ja rodut, taisteluohjeet manageri antaa, maine ratkaisee (alle 10 ja
peli päättyy), kausittaiset sankarit. Nykyinen jatkaja: Arena 8: Liberatio.

**Mihin nojaa jo nyt:**
- Turnaukset (`src/loot.rs`, `march_tourney`, mestarien messut): satunnaisia,
  ratkaistaan `joust()`-funktiossa abstraktisti.
- Ruututaistelu + replay ja PvP-taistelukortit.
- Pelaajan valitsemat varusteet (`Character.kit`, site ⚔️ Gear, MCP `set_gear`)
  ja 🛡/⚖/⚔-asento: juuri managerin ohjausvivut.

**Kevyt muoto:**
- Kiinteä viikkoaikataulu, tiedossa etukäteen (ks. kiinteät riippuvuudet).
- Kukin kansa nimeää mestarin tai 2-3 hengen joukkueen. Pelaaja toivoo
  edustajan, valitsee varusteet ja asennon; hahmo matkustaa areenalle itse.
- Pudotuspelikaavio (myöhemmin ehkä divisioonat/sarja Areena 5:n tapaan),
  ottelut ruututaisteluna, tylpät aseet, ei kuolemia.
- Site: Cup-välilehti, kaavio, jokainen ottelu replaynä. Palkinto renown,
  pokaali ja ehkä uniikki tavara.
- Matka itsessään tuottaa tarinaa: kuka lähtee, kuka jää kotia vartioimaan.

**Avoimet:** yksi kiinteä areenapaikka vai kiertävä isäntä; korvaako cup
satunnaiset turnaukset; voiko taitokilpailuja (messut) olla samassa cupissa;
tarvitaanko areenalle oma taistelunäkymä vai riittääkö nykyinen replay
parannettuna (Areena 5:n tyylinen kahden gladiaattorin kaksintaistelunäkymä).

## Järjestys, jos tehdään

Cup ensin: se on halvempi (aikataulu, kaavio, näkymä; taistelu on jo olemassa).
Luolasto sen jälkeen, kun loot-pudotukset on viritetty.
