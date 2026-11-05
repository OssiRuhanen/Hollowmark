# Vanha Kuningaskäärme: pitkä mysteeri livemaailmaan (luonnos 2.11.2026)

## Miksi

Kaikki pelissä ratkeaa nyt grindaamalla: taitoa, tavaraa, rahaa. Mikään ei vaadi
tiedon keräämistä, jakamista ja päättelyä viikkojen yli. Lohikäärme, jonka pesää
ei löydä, on ensimmäinen asia, jonka hahmot joutuvat oikeasti *selvittämään*.
Samalla se antaa kasautuvalle kullalle vihollisen: lohikäärme hakee lihavimman
kassan.

Tämä ei ole labikokeilu vaan quest w1:een (tai seuraavaan kauteen). Sen on
tarkoitus kestää kuukausia tai vuosia oikeaa aikaa (1 kk ≈ 1000+ pelipäivää).

## Päätetty (käyttäjä 2.11.2026)

- Lohikäärme on **oma LLM-hahmo** kuten Nagash, eikä sääntöpohjainen olento.
- Pesä löytyy **pala kerrallaan pienemmillä questeillä**, ei explore-taidolla.
  Taitoja tarvitaan, mutta ratkaisu vaatii päättelyä.
- **Pelaajat saavat ratkoa** arvoituksia hahmojensa puolesta (kuiskaukset, MCP).
- **Logos kirjoittaa arvoitukset automaattisesti.** Moottori arpoo vastaukset.
- **Seitsemän sinettiä, ja jokaisesta saa kartan palan, joka on esine.** Paloja
  voi varastaa, myydä ja lunastaa.
- **Tarina kytkeytyy olemassa olevaan loreen** (vanhat kuninkaat, Royal Treasury
  Archive, Kings' Strongroom, Great Seal, Wyrm's Bed).
- **Tulee w1:een.** (2.11.)
- **Mallit kuten muillakin:** päivä Luna, yö Sol. (2.11.)
- **Onnistunut ryöstö vie 10 %** kassasta. (2.11.)
- **Ongelma kaikille:** ryöstöt kiertävät kansoja, eivät osu aina rikkaimpaan.
  (2.11.)
- **Lohikäärme ei tapa, eikä sitä tapeta ryöstöllä.** Ryöstö on "dps check":
  saavatko puolustajat sen peloteltua pois ennen kuin se ehtii viedä kullan.
  (2.11.)

## Tarina

Vanha kuningaskunta ei kaatunut sotaan. Sen kaatoi lohikäärme, joka vei
kuninkaiden kullan, ja siksi Archiven puristimet ovat tyhjät. Kuninkaiden
viimeiset vartijat seurasivat sitä pesään asti. Tappaa he eivät sitä voineet,
joten he sitoivat sen uneen ja kätkivät tien pesään seitsemällä sinetillä.
Tiekartan he pilkkoivat seitsemään osaan ja kätkivät palat ympäri laaksoa.

Nyt sinetit heikkenevät, ja lohikäärme herää välillä. Se muistaa pesänsä, mutta
ei sinettejä eikä sitä, miten vartijat ne tekivät. Se tietää vain, että joku
voi avata tien ja että avaajat tulevat sen kullan perään.

**Wyrm's Bed on harhautus.** Siellä lepäävät tavalliset hoard wyrmit, ja kaikki
olettavat pesän olevan siellä. Kuningaskäärmeen pesä on muualla.

**Kings' Great Seal** (strongroom) on ensimmäisen sinetin avain tai ainakin sen
arvoituksen osa: kuninkaiden sinetti avaa kuninkaiden sinetit.

## Lohikäärme hahmona

- **Nimi ja persoona** tulevat contentiin (world.json-hahmo, oma laji `dragon`).
  Se on vanha, ylpeä, ahne ja kärsivällinen. Se valehtelee mielellään ja käy
  kauppaa kuin ruhtinas.
- **Rytmi on unta.** Lohikäärme nukkuu pitkään ja herää 30–60 pelipäivän
  välein muutamaksi päiväksi. Jokainen avattu sinetti heikentää unta, ja silloin
  se herää useammin. Mitä lähempänä ratkaisu on, sitä vaarallisemmaksi maailma
  muuttuu.
- **Verbit hereillä:** lennä ja ryöstä (ks. Ryöstö alla), vaadi veroa (kansa maksaa tai kärsii), puhu (kenen
  kanssa tahansa ja missä tahansa, missä se lentää), lahjo (kultaa tai lupaus
  säästää), kätke (vie kartan palan, jos tietää missä se on, esim. ryöstössä),
  nuku.
- **Mitä se tietää:** oman pesänsä paikan ja sen, mitä on kuullut ja nähnyt.
  Sinettejä se ei tiedä. Se voi lipsauttaa vihjeen pesästään, tai valehdella.
- **Lohikäärmekultti:** kansa voi liittoutua sen kanssa (vero vastaan suojelu
  tai kilpailijan polttaminen) ja pettää sen myöhemmin. Tähän käytetään
  olemassa olevaa diplomatiaa (stance, pact), ei uutta järjestelmää.
- **Tappaminen:** ulkona sitä ei voi tappaa, vain ajaa pois (ks. Ryöstö).
  Kotonaan se on liian vahva rynnäkölle. Sen heikkous on viimeinen
  arvoitus, jonka vastauksen moottori arpoo samaan tapaan kuin sinettien
  vastaukset. Vaihtoehtoisesti sen kanssa voi tehdä sopimuksen pesällä.

## Ryöstö: ongelma kaikille, torjuttavissa

**Kohde kiertää.** Moottori antaa lohikäärmeelle kohdelistan, ja LLM valitsee
siitä (sillä voi olla kaunoja ja liittolaisia). Listalla ovat kansat, joilla on
kassassa kultaa ja joita ei ole ryöstetty pisimpään. Käytännössä listan muodostavat
ne, joiden viimeisestä ryöstöstä on kulunut eniten aikaa, ja siitä jätetään pois
viimeksi ryöstetty kansa. Rikkaus ei siis yksin ratkaise, ja jokainen kansa on
vuorollaan uhattuna. Kultin kansa voi ostaa itsensä pois listalta verolla, mutta
silloin vuoro siirtyy muille, mikä on oma juonensa.

**Ennusmerkki ennen iskua.** Lohikäärme kiertää kohteen yllä päivää ennen
ryöstöä ("a great shadow circles over Ashford"). Kohdekansa näkee sen yöllä ja
voi kutsua puolustajat koolle: muster, bändit, liittolaiset ja palkatut
miekkamiehet. Ilman varoitusta torjunta olisi tuuria. Varoituksen kanssa se on
valmistautumista ja diplomatiaa, kuten "auttakaa meitä, ensi kerralla autamme
teitä".

**Isku on dps check, ei taistelu kuolemaan.** Muutama kierros, jossa
lohikäärme rynnistää kassalle ja puolustajat iskevät sitä:
- Paikalla olevat puolustajat (kansan omat, liittolaiset ja vartijat) tekevät
  vahinkoa olemassa olevilla taistelusäännöillä: aseet, taidot ja jousilla
  vähän enemmän, koska se lentää.
- Lohikäärmeellä on **pelottelukynnys**, joka kasvaa avattujen sinettien myötä.
- **Saalis = 10 % × (1 − vahinko / kynnys)**, alarajana 0. Täysi torjunta
  ajaa sen tyhjin käsin pois, ja osittainenkin puolustus kannattaa aina.
- **Lohikäärme ei tapa.** Sen iskut kaatavat puolustajia (haavat ja uupumus,
  terveys ei mene nollaan), ja se lyö tieltään eikä jää taistelemaan. Kukaan ei
  kuole, mutta haavoittunut ei tee mitään hetkeen.
- **Ajettu pois** jättää jäljen: suomuja tai veriset jäljet suuntaan, josta se
  tuli. Tämä on yksi vihjelähde pesälle ja palkitsee torjunnan. Puolustajat
  saavat kunniaa (glory) ja taistelukokemusta.
- Ryöstetystä kassasta viety kulta kertyy lohikäärmeen hoardiin, joka on
  lopullinen palkinto.

## Sinettiketju

Pesään johtaa seitsemän sinettiä. Ne avataan järjestyksessä, mutta useampi voi
olla tiedossa yhtä aikaa: avattu sinetti paljastaa seuraavan arvoituksen
löytöpaikan, ei arvoitusta itseään.

### Yksi sinetti

1. **Arvoituksen lähde** on paikka, hahmo tai tapahtuma, josta arvoituksen
   teksti löytyy: vanha kirjoitus raunioissa (luettavissa ruin-lensillä tai
   kirjurin taidolla), kuolevan erakon sanat, kaiverrus, jonka vain tietty
   ammatti tulkitsee, tai lohikäärmeen heräämisen jälkeen jäänyt jälki.
   Arvoitus on finding, joten sitä voi kertoa, myydä ja väärentää.
2. **Vastaus on teko, jonka moottori tarkistaa:**
   - **paikka** (yksi world.json-paikoista),
   - **esine** tai esineet, jotka tuodaan ja usein kulutetaan,
   - **aika**, joko vuorokaudenaika tai päivän jaollisuus ("kun kuu on pimeä" =
     päivä mod 28 ∈ jokin väli), ja
   - **kuka**: taidon minimi (esim. devotion 30) tai kokoonpano (kolme eri kansan
     hahmoa paikalla tai saman kansan bändi).
3. **Riitti** on yksi yleinen verbi: "suorita riitti tässä" vapailla
   argumenteilla (tuodut esineet ja lausutut sanat). Valikossa ei ole vaihtoehtoja,
   koska valikko vuotaisi vastausavaruuden. Option näkee vain se, joka tietää
   jonkin avoimen arvoituksen.
4. **Väärä yritys maksaa:** lohikäärme kuulee siitä (se saa tiedon seuraavassa
   heräämisessä), sama hahmo voi yrittää uudestaan vasta muutaman päivän
   päästä, ja tuodut esineet kuluvat. Arvailu ei kannata.
5. **Oikea yritys** antaa **kartan palan** (esine, relic-tyyppinen, pieni
   renown, varastettava) tekijän pakkiin ja lähteen seuraavalle arvoitukselle.
   Kaikki paikalla olleet näkevät tapahtuman, ja huhu leviää.

### Vastausten arvonta

- Moottori arpoo jokaisen sinetin vastauksen sisällön nimistä sinetin
  syntyessä: paikan, 1–2 esinettä niistä, joita jokin kansa pystyy oikeasti
  tekemään tai löytämään, ajan ja vaatimuksen. Vaikeus kasvaa sinetti
  sinetiltä: ensimmäiset onnistuvat yhdeltä kansalta, viimeiset vaativat
  mestarin työtä tai usean kansan läsnäoloa.
- Vastaukset ovat vain `state.json`:issa. Ne eivät ole contentissa, wikissä eikä
  lore.rs:n näkyvissä, joten yöllinen look ei löydä niitä.
- Esineen on oltava olemassa ja tehtävissä tässä maailmassa. Arvonta katsoo
  reseptit, eikä arvo tavaraa, jota kukaan ei voi saada.

### Logos kirjoittaa arvoitukset

- Uusi tila `riddle` Logosin herätykseen (sessioiden välissä): moottori antaa
  vastauksen ja paikan lore-kuvauksen, ja Logos kirjoittaa arvoituksen
  (2–4 riviä, vanhan kuningaskunnan äänellä, ei nimiä suoraan, kiertoilmauksia
  paikan kuvauksesta). Teksti tallennetaan sinettiin.
- Logos ei saa nähdä aiempien sinettien vastauksia omissa
  muistiinpanoissaan, ettei se vuoda niitä chatissa (CHAT.md). Chat-Logos ei
  näe arvoituksia lainkaan.

### Vihjetikkaat (ettei quest jumitu)

- Jos sinettiin ei ole tullut yhtään oikeaa edistystä esim. 100 pelipäivään
  (arvoitus löytynyt mutta ei ratkaistu), Logos kirjoittaa **lisävihjeen**,
  joka on edellistä suorempi, ja moottori pudottaa sen maailmaan: lohikäärmeen
  seuraavaan heräämiseen, erakon puheeseen tai uuteen kirjoitukseen.
- Jos arvoituksen lähdettä ei ole löydetty pitkään aikaan, lähde ilmoitetaan
  huhuna ("vanhat kertovat, että Thane's Howen kivissä on kirjoitusta").
- Tikkaita on kolme porrasta: hämärä, selvempi ja melkein suora. Vaikeus säilyy,
  mutta mikään sinetti ei jää kuolleeksi.

## Kartan palat

- Seitsemän palaa, joista jokainen on oma esine (`wyrm_chart_1..7` tai yksi
  laji, jossa on numero). Ne ovat relic-tyyppisiä: varastettavia, ryöstettäviä,
  myytäviä ja annettavia, ja ne tuovat pientä renownia.
- **Pesä aukeaa, kun yhdellä hahmolla on kaikki seitsemän palaa pakissa** ja hän
  on oikeassa paikassa. Palat kertovat tämän: jokainen pala on yksi tosi
  piirre pesän paikasta (maasto, naapuri, suunta), ja kaikki seitsemän yhdessä
  rajaavat paikan yhteen. Kuusikin palaa riittää taitavalle päättelijälle,
  jolloin varkaan kannattaa yrittää ennen kuin palat ovat koossa.
- Palojen hajonta on tarkoituksellista. Eri kansat avaavat eri sinettejä, joten
  ne joutuvat ostamaan, vaihtamaan, varastamaan, liittoutumaan tai sotimaan.
- Lohikäärme yrittää saada palat itselleen ja tuhota ne. Se voi ryöstää palan
  tai lahjoa jonkun tuomaan sen. Tuhottu pala ei katoa kokonaan: sen sinetti
  voidaan avata uudestaan, mutta arvoitus on uusi ja vaikeampi.

## Mitä hahmot näkevät

- **Yö:** "What you know of the Old Wyrm's seals" -osio vain niille, jotka
  tietävät jotain: tunnetut arvoitukset, omat yritykset (väärä: paikka X, esine
  Y), kansan hallussa olevat palat ja palojen piirteet sekä tunnetut huhut
  muiden paloista. Päättely tehdään yöllä. Ilman koottua näkymää mitattaisiin
  muistia, ei päättelyä.
- **Päivä:** vain riitti-optio, ja vain sille, joka tietää avoimen arvoituksen.
  Muiden prompti ei kasva.
- **Herääminen:** kaikki kuulevat lohikäärmeen heräävän ("the sky over X burns").
  Ryöstö näkyy ryöstetylle kansalle ja paikalla olleille.
- **Sivusto:** sinettien tila julkisena (montako auki, kuka pitää paloja, jos se
  tiedetään), fog of warin mukaan. Arvoitukset näkyvät vain kansalle, joka ne
  tietää. Wikissä on tarina ja säännöt, ei vastauksia.

## Moottoriin

- `World.dragon_quest { seals: Vec<Seal>, lair: PlaceId, weakness, hints }`
  serde-defaultilla, ja `Seal { answer, riddle_text, source, opened_by, tries,
  last_progress, hint_level }`.
- Yksi verbi `rite` (actions::begin validoi vapaat argumentit sisältönimiksi)
  ja yksi tarkistus vastausta vasten.
- Lohikäärme on world.json-hahmo, jolla on oma brain-asetus kuten Nagashilla.
  Uni ja herääminen kulkevat sim.rs:n aamunkoitossa, ja hereillä se valitsee
  verbinsä kuten muutkin.
- Logos `riddle`-tila `scripts/cycle.sh`:ään: jos sinetiltä puuttuu teksti tai
  vihje on erääntynyt, Logos kirjoittaa sen ennen seuraavaa sessiota.
- Yön osio view.rs:ään, riitti-optio, health-osio, wiki (viewer/rules.md) ja
  sivuston sinettitila.

## Mittaaminen (testin ydin)

Health-osio "The Old Wyrm":
- avatut sinetit ja aika arvoituksen löytymisestä ratkaisuun,
- yritykset ja väärät yritykset (kuka, mitä kokeili), jotta näkyy, oliko kyse
  päättelystä vai arvailusta,
- jaettiinko arvoituksia ja vihjeitä (oman kansan kesken / muille / myytiin),
- väärennetyt vihjeet ja kuka niihin uskoi,
- palojen liikkeet (kauppa, varkaus, ryöstö, lohikäärme),
- montako vihjetikkaiden porrasta kului sinettiä kohti,
- ratkaisivatko hahmot itse vai pelaajat kuiskauksilla.

Lisäksi kerätään yösuunnitelmien rivit, joissa arvoitus mainitaan, jotta
päättelyn kulkua voi lukea jälkikäteen.

## Vaiheet

1. **Runko (rakennettu 3.11.2026, `src/wyrm.rs`):** Vharrun the Old Wyrm, oma kansa
   "The Old Wyrm", piilotettu pesä `wyrmlair` ilman teitä. Herää 30–60 päivän välein
   72 tunniksi (herätessään yösuunnitelma), lentää minne vain 2 tunnissa, kiertää
   (`circle`) ja iskee 24 h myöhemmin, `relent` peruu, `slumber` nukkumaan. Isku:
   4 kierrosta taistelusäännöillä, pelottelukynnys 1000 vahinkoa, saalis
   10 % × (1 − vahinko/1000). Kohteina kolme pisimpään rauhassa ollutta kansaa,
   joilla on vähintään 200 kolikkoa, ei koskaan viimeksi ryöstettyä. Kukaan ei voi
   hyökätä siihen, varastaa siltä tai sitoa sitä, eivätkä olennot käy sen
   kimppuun; puhua, antaa, tarjota ja kirjoittaa saa. Pois lentäessään se lentää
   pesänsä suuntaan (ensimmäinen vihje). Peruminen (`relent`) vasta kun
   kynsissä on vähintään puolet kymmenyksestä. Taidot performing 50,
   investigation 60.
   Labrat 3.11.: Veljeskunta maksoi kahdesti 10 000 kolikon veron. Ilman
   rajaa lohikäärme perui iskun lupauksesta, 26 kolikosta tai 500 kolikosta.
   Isku Veljeskuntaan: 7 puolustajaa, 359 vahinkoa. Isku Pactiin: 11
   puolustajaa ja 5 vartijaa, 644 vahinkoa. Pactin Jack lupasi olla
   aseissa iskun hetkellä.
   Alkuperäinen kuvaus: lohikäärme-hahmo, uni/herääminen, ryöstö ja puhe. Ei vielä
   sinettejä. Katsotaan, millainen hahmo siitä tulee ja mitä kansat tekevät.
2. **Kolme ensimmäistä sinettiä (rakennettu 3.11.2026, `src/wyrm.rs`):** sinetit
   syntyvät yksi kerrallaan (`wyrm.seals`), ensimmäinen session alussa Kings'
   Strongroomiin. Vastaus arvotaan: paikka (ei koti eikä piilopaikka), 1–2
   tehtävää tai kerättävää tavaraa (arvo ≤ 20/60/200), sinetistä 2 alkaen neljän
   tunnin ikkuna ja taito 30/50. Arvoituksen kirjoittaa yömalli Logosin äänellä
   (`scribe` session alussa). Jos malli ei vastaa, yritetään seuraavassa sessiossa.
   Lähteellä `read_seal` (2 h) antaa arvoituksen löydöksenä (`intel` about
   `seal:N`), jota uudemmat eivät työnnä pois ja jonka voi kertoa. `rite`
   (items, words, 1 h) näkyy vain arvoituksen tietävälle. Laitettu kuluu aina, väärä
   estää 3 päivää, ja oikealla paikalla "kivet ovat lämpimät". Oikea riitti
   antaa kartan palan `wyrm_chart_N` (renown 60, suuntima ja etäisyys pesään
   vastauspaikasta) ja löydöksen seuraavan lähteen paikasta, puolittaa
   lohikäärmeen jäljellä olevan unen ja kertoo sille jokaisesta riitistä.
   Vihjetikkaat: luettu mutta ratkaisematon 100 päivää → selvempi luenta (3 kertaa),
   lukematon 60 päivää → huhu lähteestä. Logos ja chat-Logos eivät saa paljastaa
   vastauksia (logos/PROMPT.md, CHAT.md). Mitataan, ratkeavatko ne
   (tapahtumat `seal_read`, `seal_rite`, `seal_broken`, `wyrm.rites`).
3. **Sinetit 4–5 (4.11.2026):** `SEALS_NOW = 5`. Sinetit 1–3 murtuivat päivään
   4519 mennessä (2. ja 3. noin kolmessa viikossa). 4 ja 5 tehdään tämän hetken
   maailmasta: tavarat vain sellaisia, jotka joku elävä osaa tehdä (resepti ja
   taito) tai joita kasvaa jossain, arvo ≤ 300/400, taito 60/70, jota vähintään
   kahdella elävällä on (w1:ssä 70+ kuudessa taidossa, 90+ kahdessa). Jos sinetti
   murtui ennen kuin seuraava oli olemassa, `scribe` synnyttää seuraavan session
   alussa ja murtaja saa tiedon sen lähteestä.
4. **Sinetti 6 (5.11.2026):** `SEALS_NOW = 6`, arvo ≤ 500, taito 75 (≥2 elävällä).
   Tunnin sijaan kaksi todistajaa (`witnesses`): kaksi muuta hereillä riitin tekijän
   vieressä, mistä kansasta tahansa. Käyttäjä: testataan, saadaanko muita mukaan.
   Aikaikkunat ovat hyvä yhteistyön testi, mutta hahmot eivät osu aikatauluihin;
   se korjataan erikseen.
   Sinetti 5 murtui tickillä 111076. Kaikki viisi palaa ovat Crimson Pactin taloissa
   Bloodbriarissa. Käyttäjä päätti, että sinetti 7 ja pesän finaali (heikkous,
   sopimus) suunnitellaan myöhemmin, kun kuudes on auki.
5. **Sinetti 7, pesä ja kaato (6.11.2026):** `SEALS_NOW = 7`. Seitsemäs sinetti: arvo ≤ 600,
   taito 75 ja kahden kansan kädet (`peoples: 2`): vähintään yksi toisen kansan hahmo hereillä
   tekijän vieressä. Käyttäjä valitsi, koska palat ovat eri kansoilla (Pact 4–5, Veljeskunta
   varasti kolmannen, kuudes menee luultavasti Ashfordille).
   Kaikki seitsemän palaa kantava tietää tien pesään (`knows_way`) ja pääsee ovesta. Pesässä
   on vartijoiden viimeinen kaiverrus (`read_seal` pesässä, 2 h), joka kertoo heikkouden
   (`wyrm.bane`): yhden aseen, jonka joku elävä seppä osaa tehdä. Heikkouden tietävä voi
   hyökätä (`assail`) lohikäärmeen kimppuun, kun se on pesässä. Mukana ovat kaikki paikalla
   hereillä olevat, jotka kantavat asetta; muiden iskut kimpoavat. Hyökkäys kestää 4
   kierrosta, ja pesässä lohikäärme tappaa kaatamansa. Haavat (`wyrm.wounds`) säilyvät ja
   paranevat 100 päivässä, ja 3000:ssa se kaatuu. Saalis: aarre jaetaan tasan lopussa
   pystyssä olleiden kansoille, kukin saa 300 pysyvää renownia, ja ensimmäinen saa munan
   (`wyrm_egg`, renown 200).

   Logoksen piilotie (92827a0) Kings' Barrow'sta pesään saa löytyä explorella, mutta
   tien päässä on vartijoiden sinetöity ovi: sen läpäisee vain lohikäärmeen oma kansa
   ja se, jolla on kaikki seitsemän kartan palaa pakissa (`wyrm::sealed`, `neighbors`
   ja travel). Käyttäjän päätös 3.11.2026.
6. **Jos lohikäärme kaatuu:** muna tai poikanen, josta uusi kierros alkaa.

## Avoimet kysymykset

1. Pelottelukynnyksen taso: kuinka monta puolustajaa ja millä tasolla tarvitaan
   täyteen torjuntaan? Kalibroidaan `calibrate`-työkalulla w1:n taistelijoita
   vasten. Ehdotus: yksi kansa yksin torjuu noin puolet, ja kokonaan vasta
   liittolaisten kanssa.
2. Viekö ryöstö myös aarteita ja kartan paloja, vai pelkkää kultaa? (Ehdotus:
   kulta aina, kartan pala vain, jos se on kassassa ja ryöstö onnistuu täysin.)
