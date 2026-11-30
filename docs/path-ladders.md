# Polkujen tikkaat rankkiin 50, polkukytkimet ja rakennusbalanssi

Kävelykeskustelu 30.11.2026 (Ossi ja Claude). Pohjana on rakennusten staattinen katselmointi (`content/buildings.json`, reseptiketjut) ja polkurankin nousun laskenta, ks. `docs/research/balance/labour.py` ja `climb.py`.

Tämä on toteutettava suunnitelma agentille. Luvut ovat lähtöarvoja, joita säädetään pelin mukaan. Tärkeintä on, että jokaisella polulla on suunta, jota kohti rakentaa.

## 0. Päätökset (Ossi)

1. **Jokaisella polulla on sisältöä vähintään rankkiin 50 asti.** Lisää voi tulla myöhemmin.
2. **Syvät rakennukset avaavat pelaajalle kytkimiä (toggle), eivät mikromanagerointia.** Kytkin on pysyvä linja: pelaaja kääntää sen päälle ja pois, kun haluaa. Valintoja on vähän, koska peli on hidas simulaatio ja pelaaja antaa vain suunnan. Hahmot lukevat kytkimen kansansa linjana ja toimivat sen mukaan. Hahmoillekin saa aueta uusia tekoja, mutta pääpaino on pelaajan valinnoissa.
3. **Kytkimet eivät ole ilmaisia.** Hinta on ensinnäkin se, että polku on pitänyt valita. Lisäksi niillä voi olla ylläpitokuluja (rahaa, ruokaa), erityisesti NPC-puolustajilla. **Syvemmät rankit pienentävät kuluja**, joten rakennuksilla on kaksi tehtävää: ne avaavat ja ne halventavat.
4. **Kansa erikoistuu kahteen polkuun, endgamessa ehkä kolmanteen.** Hinta nousee niin jyrkästi, ettei useampi ole järkevä.
5. **Diplomatia (court) ei kovakoodaa toisen pelaajan valintoja pois.** Court-rakennukset kasvattavat kapasiteettia ja tietoa (paikkoja, nopeutta, näkyvyyttä), eivät pakota ketään mihinkään. Kieroilun pitää olla mahdollista.
6. **Ensi kaudella jokaisella pelaajalla on oma faktio.** Toisen faktioon ei voi liittyä, mutta hahmo voi loikata. Loikkaus on hyvä koukku.
7. **Karttaa ja nodeja on tarpeeksi.** Kartta kasvaa faktioiden mukana, eikä siihen tarvita muutoksia.
8. **Balanssi korjataan molemmilla tavoilla:** selvät numerovirheet korjataan heti, ja lisäksi selvitetään, miksi agentit jättävät tietyt rakennukset rakentamatta (uptake).
9. **Näkyvyys:** pelaaja näkee vain sen, mitä hänen hahmonsa ovat oikeasti saaneet tietää, lyhyinä riveinä (esim. "Rumour: Vel and the Pact signed something in secret."). Erillistä tiedusteluruutua ei tehdä. Fog of war laajennetaan kattamaan tämä (`src/fog.rs`). Tämä pitää ratkaista ennen court- ja shadow-tikkaita.

## 1. Nykytila: mihin polut loppuvat

Viimeinen `path_rank`-portti kullakin polulla (`content/buildings.json`):

| polku | viimeinen avaus | portteja | tarve |
|---|---|---|---|
| sea | fleet_arsenal @95 | 13 | valmis |
| forge | iron_gatehouse @55 | 7 | valmis |
| land | sun_kiln @45 | 3 | +1 (@50) |
| craft | cooperage @30 | 6 | +3 (40–50) |
| trade | letter_house @30 | 3 | +4 (35–50) |
| faith | stillroom @20 | 2 | +3 (30–50) |
| war | citadel_of_banners @10 | 1 | +4 (20–50), kiireellisin |
| court | palace_of_envoys @10 | 1 | +4 (20–50), kiireellisin |
| shadow | undercity @10 | 2 | +4 (15–50), kiireellisin |

War-rankin nostaminen 60:een on kallein kaikista (~26 000 h), eikä se avaa mitään rankin 10 jälkeen. Courtilla ja shadow'lla tilanne on sama.

## 2. Uusi mekaniikka: polkukytkimet (policies)

> **Päätös 30.11.2026 (Ossi):** ei uutta `policies.json`-järjestelmää. Suuri osa ehdotetuista kytkimistä on jo olemassa vipuina tai motioneina: `war_plan` (attack/defend ≈ border posture), sellswordien palkkaus ja barracks-joukot (`Hire` ≈ mercenaries ja levy), `Toll` (≈ tolls), `toward` (trade shun/wary/seek ≈ market open/protectionist), salaiset allianssit (`Accept { secret }` ≈ chancery) ja rumour-verbi (≈ rumour_mill). Polun rankki ja syvät rakennukset **parantavat olemassa olevia vipuja** (halvempi upkeep, paremmat joukot, enemmän paikkoja). Contentiin tulee yksi yleinen kenttä, joka kertoo, mitä rakennus tai rankki muuttaa missäkin vivussa. Uusi vipu tehdään vain sille, mitä ei vielä ole: siege doctrine, takuu, embargopyyntö ja poach. Alla oleva alkuperäinen suunnitelma jää taustaksi.
>
> Kuolleet polut (war, court, shadow) ovat kuolleita myös siksi, että Logoksen craft wake syventää vain käytössä olevaa polkua (sea 105 wakessa 2129, war ja court yhä rankissa 10). Tikkaat tehdään käsin siemeneksi, ja craft wake saa säännön syventää mieluiten lyhintä polkua, jolla joku kansa seisoo.


Moottoriin tulee yleinen mekanismi. Kytkimien nimet ja arvot ovat contentissa, AGENTS.md:n mukaisesti (substantiivit contentiin, verbit moottoriin).

- **Data:** `content/policies.json`. Jokaisella kytkimellä on `path`, `path_rank` (milloin se aukeaa), `options` (esim. `["defensive","raiding"]` tai on/off), `upkeep` päivässä (bag tai coin), upkeepin pienennys polun rankin mukaan (esim. `upkeep_cut_per_rank`, katto 50 %) ja vaikutus.
- **Tila:** `Faction.policies: BTreeMap<String, String>` (serde default, eli vanha `state.json` toimii sellaisenaan).
- **Kuka kääntää:** pelaaja sivuston kautta (`site.rs`, sama reitti kuin proposals tai whispers). Ilman pelaajaa neuvosto tai despootti voi kääntää kytkimen yövalintana (myöhemmin). Kaikki kytkimet ovat oletuksena pois päältä.
- **Mitä hahmo näkee:** yksi rivi yönäkymässä, esim. `Your people's policy: border posture RAIDING (upkeep 6 coin/day).`. Rivi näytetään vain niille, joita se koskee, AGENTS.md:n promptisäännön mukaisesti.
- **Upkeep:** veloitetaan aamunkoitteessa kansan varastosta tai kassasta. Jos maksu ei riitä, kytkin kääntyy pois ja kansa saa tapahtuman ("the mercenary company left unpaid").
- **Määrä:** enintään 3–5 kytkintä per polku, ja kukin aukeaa omalla rankillaan.
- Polkua, jota kansa ei ole syventänyt, ei käytännössä voi käyttää (rankkiportti). Tämä riittää hinnaksi valinnasta.

## 3. Tikkaat polku kerrallaan

Jokaiselle portille tehdään rakennus contentiin ja tarvittaessa kytkin `policies.json`:iin. Nimet ovat ehdotuksia.

### War (passiivinen: NPC-puolustajat, palkkasoturit, piiritys)

Ossi: kaiken pitää liittyä sotimiseen ja olla passiivista, eli NPC-puolustajia ja -hyökkääjiä, palkkasotureita, parempia yksiköitä ja lisää piiritystä.

| rank | rakennus (ehdotus) | avaa |
|---|---|---|
| 20 | muster_field | kytkin **levy** (on/off): kotona pidetään NPC-nostoväkeä, joka puolustaa. Upkeep ruokaa ja rahaa. |
| 30 | mercenary_hall | kytkin **mercenaries** (on/off): palkattu komppania, jatkuva rahavuoto. Komppania paranee rankin myötä. |
| 40 | siege_works | kytkin **siege doctrine** (storm / starve): rynnäkkö vahingoittaa muureja nopeasti, nälkäpiiritys katkaisee kohteen ruoan ja tuonnin hitaasti. Lisäksi parempi piirityskalusto. |
| 50 | war_council | kytkin **border posture** (defensive / raiding): raiding lähettää NPC-ryöstöretkiä vihollisen karavaaneja vastaan ilman täyttä sotaa. Defensive vahvistaa puolustusta. |

Upkeep laskee war-rankin mukaan. Kytkimet kytketään `docs/grand-strategy.md`:n warscoreen (ryöstöt ja piiritykset tuovat pisteitä).

### Court (kapasiteetti ja tieto, ei pakkoa)

Sääntö: court-rakennukset kasvattavat sitä, mitä voit tehdä ja tietää, mutta ne eivät koskaan pakota toista kansaa. Ensi kaudella pelaajia on enemmän ja diplomatialla isompi rooli: allianssit, suojautuminen ja kieroilu.

| rank | rakennus (ehdotus) | avaa |
|---|---|---|
| 20 | embassy | enemmän sopimus- ja allianssipaikkoja (kuten EU4:n diplomaattiset suhteet). Näet toisen kansan relations-luvun ja kaunat itseesi. |
| 30 | chancery_of_seals | **salaiset sopimukset**: sopimus, jota muut eivät näe. Rankki kasvattaa paikkojen määrää. Lähettiläät liikkuvat nopeammin. |
| 40 | hall_of_guarantees | **takuu**: julkinen lupaus puolustaa pientä kansaa, jolloin hyökkäys sitä vastaan tarkoittaa sotaa takaajan kanssa. **Saarto- eli embargopyyntö** liittolaiselle ("älkää käykö kauppaa X:n kanssa"). Liittolainen voi suostua, suostua ja jatkaa salaa, tai kieltäytyä. Court-rankki parantaa kiinnijäämisen todennäköisyyttä. |
| 50 | congress_hall | **rauhanvälitys**: kolmas osapuoli lopettaa sodan ja saa siitä palkkion. Pidemmät sopimukset. Suhteet palautuvat petoksesta nopeammin. Uskollisuus: omia hahmoja on vaikeampi houkutella loikkaamaan. |

Kytkin: **diplomatic stance** (open / closed), rankki 30. Kaikki pyynnöt ovat pyyntöjä, ja vastaanottaja päättää itse.

### Shadow (courtin vastapari: kieroilu, salaisuudet, loikkaukset)

| rank | rakennus (ehdotus) | avaa |
|---|---|---|
| 15 | rumour_mill | huhut, jotka laskevat kahden muun kansan välistä relations-lukua hitaasti |
| 20 | smugglers_route | kytkin **smuggling** (on/off): omat karavaanit kiertävät embargot |
| 30 | sleeper_house | nukkuva agentti toisen hovissa: näet sen salaiset sopimukset |
| 40 | forgers_chancery | väärennetyt sopimukset: toinen kansa saadaan näyttämään lupauksensa rikkojalta |
| 50 | shadow_council | ohjaa toisen kansan valintoja hieman sisältäpäin. **poach**: houkuttelee toisen kansan hahmoja loikkaamaan (courtin uskollisuus vastustaa). |

Kytkin: **stance** (quiet / aggressive). Aggressive saa enemmän aikaan, mutta jää useammin kiinni.

### Faith

| rank | rakennus (ehdotus) | avaa |
|---|---|---|
| 30 | pilgrim_road | pyhiinvaellukset: muiden kansojen hahmot vierailevat pyhätöissäsi ja jättävät rahaa tai hyvää tahtoa |
| 40 | order_house | pyhät ritarikunnat: passiiviset puolustajat (templarit elävillä, luuritarit undeadeilla), upkeepillinen kytkin |
| 50 | synod | kytkin **crusade / tolerance**: crusade antaa sotatavoitteen toista uskoa vastaan, tolerance parantaa suhteita |

#### Oma uskonto ja uskomuspuu (Civ 6:n pantheon ja beliefs)

- Pelaaja **perustaa oman uskonnon**, nimeää sen ja avaa sille uskomuksia (beliefs) yksi kerrallaan. Näin hän muovaa, millainen uskonto oikeasti on ja mitä se antaa. Jokainen uskomus on pysyvä valinta, mikä sopii kytkinfilosofiaan (hidas suunta, ei mikromanagerointia).
- **Uskomuspaikat aukeavat faith-rakennuksista, eivät seuraajien määrästä** (Ossi). Esimerkiksi chapel avaa 1. uskomuksen, high_basilica 2., order_house (@40) 3. ja synod (@50) 4. Näin usko pysyy oikeana polkuvalintana.
- **Founder- ja follower-uskomukset:** founder-uskomus kuuluu vain perustajakansalle, follower-uskomus kaikille uskoon kääntyneille. Uskon levittäminen hyödyttää siis muita vähän ja perustajaa enemmän.
- **Leviäminen:** hahmot pyhättöjen lähellä ja pyhiinvaeltajat (pilgrim_road @30) kääntyvät hitaasti. Usko voi levitä rajojen yli. Tällöin crusade/tolerance-kytkin merkitsee jotain, koska toisten kansojen hahmot voivat jakaa uskosi.
- **Näkyvyys:** jokaisella hahmolla on sivustolla (viewer) uskonnon ikoni.
- Pohjana on `content/faiths.json` (nyt 1 usko: The First Flame).
- **Avoin:** annetaanko bonus kansalle (kun suurin osa uskoo) vai yksittäiselle hahmolle? Ossi kallistuu kansaan, mutta hahmokohtainen on myös mahdollinen.

### Trade (kytketään karavaanisuunnitelmaan, `docs/grand-strategy.md` §10)

| rank | rakennus (ehdotus) | avaa |
|---|---|---|
| 35 | caravan_yard | karavaanipäivitykset: ensin nopeus, sitten kantokyky ja vartijat (kolmio) |
| 40 | trade_post | kauppapaikat vierailla markkinoilla: parempi hinta siellä |
| 45 | toll_house | kytkin **tolls** (on/off): tulli reiteille, jotka kulkevat oman maan läpi |
| 50 | monopoly_house | monopoli: jos hallitset suurinta osaa harvinaisesta tavarasta, säädät sen hintaa hieman |

Kytkin: **market** (open / protectionist), rankki 40.

### Craft

| rank | rakennus (ehdotus) | avaa |
|---|---|---|
| 40 | master_workshop | parhaat käsityötuotteet saavat laatubonuksen |
| 45 | guild_contracts | muut kansat voivat tilata sinulta tavaraa sopimuksella |
| 50 | (kytkin) | **production**: mass / masterwork, eli määrä tai laatu |

### Land

| rank | rakennus (ehdotus) | avaa |
|---|---|---|
| 50 | relief_granary | nälänhätäapu tai kytkin **food exports** (on/off) |

## 4. Erikoistuminen: polkukohtaisen hinnan porrastus

Nyt (`World::priced`, `top_paths`, `src/state.rs`) polun ulkopuolinen rakennus maksaa ×2. `top_paths` palauttaa kaksi parasta rankkia (tasapelit mukaan lukien) sekä kaksi `made_for`-polkua, joten normaalihintaisia polkuja voi olla jopa neljä. Rikas kansa maksaa tuplahinnan helposti.

Muutos: järjestä kansan polut rankin mukaan.
- 1. ja 2. polku: ×1
- 3. polku: ×2
- 4. ja sitä alemmat: ×4

Ratkaistava: lasketaanko `made_for` edelleen omaksi polukseksi? Ehdotus: `made_for` takaa ×1:n vain niin kauan kuin kansalla ei ole kahta rankattua polkua (alkupelin apu), ja sen jälkeen ratkaisee rankkijärjestys. `off_note` päivitetään näyttämään kerroin ("x4: your fourth path"). Rare finds (`found`) pysyvät perushinnassa kuten nyt.

## 5. Balanssikorjaukset (numerot)

Tunnit on laskettu `labour.py`:llä (halvin lähde, ei matkoja eikä taitoja), joten ne kelpaavat vertailuun, eivät absoluuttisiksi arvoiksi.

| # | rakennus | ongelma | korjaus (lähtöarvo) |
|---|---|---|---|
| B1 | high_basilica | renown 100 per taso 550 h:lla, kun muilla suurrakennuksilla 40–70 per taso 750–1300 h:lla. Noin 2–4 kertaa tehokkaampi, ja kauden kruunu ratkeaa renownilla (`docs/season.md`). | `renown` 100 → **50** |
| B2 | black_library | 400 renownia kertarakennuksena (vain Black Library), noin neljä kertaa halvempi per renown kuin basilikan tasot | 400 → **200**, koskee myös jo rakennettua (Ossi 30.11.) |
| B3 | farm | 80 plank + 10 tools ja vain 5 vehnää/pv (sun_kiln 30/pv suoraan varastoon). Lokakuun balanssissa hinta oli 8 plank + 1 tools. | `regen_per_day` 5 → **12**, `max` 20 → 40; TAI hinta → 40 plank + 4 tools. Valitse toinen ja kokeile lab-maailmassa. |
| B4 | ossuary | undeadien perusrakennus, 200 stone + 80 bones, tuottaa 0,3 luuta/pv | `regen_per_day` 0.3 → **2**, `max` 3 → 10; harkitse hintaa 120 stone + 40 bones |
| B5 | caravanserai | 3 asuntoa, 500 varastoa ja yard 64 h:lla, halvempi kuin house. Silti sitä ei ole rakennettu kertaakaan 150 sessiossa (kommentti `src/view.rs`:ssä). | **ei numeromuutosta**, vaan uptake: selvitä, miksi yö ei nimeä sitä (ks. §6) |
| B6 | race_sawmill | 40 plankkia/pv noin 50 h:lla, maksaa itsensä takaisin kahdessa päivässä | seuraa; jos lankku menettää merkityksensä, 40 → 25 |
| B7 | scorpion | +1 puolustus 114 h:lla (heikoin) | ok, koska skyward (lohikäärme). Ei muutosta, mutta varmista, että muistiinpano kertoo sen. |
| B8 | iron_gatehouse | +2 puolustus 305 h:lla, rank 55 | defense 2 → 4 per taso tai garrison ×2 |
| B9 | cathedral, black_pyramid | landmark, mutta ei renownia eikä rankkeja | tarkista, onko tahallista; jos ei, renown noin 40 ja `ranks` 5 |

Lisäksi undeadien land-polulla on vain 9 rakennustyyppiä (ihmisillä 19), koska `farm` on `species: ["human"]` ja coop, fold, sty, byre, mill ja sun_kiln vaativat farmin. Jos undead-kansa on tehty landille, sen tikkaat ovat lyhyet. Ehdotus: undead-vastine farmille (esim. grave_field), jolla on sama `station`, jolloin `own_kind` hoitaa sen.

## 6. Uptake-selvitys (miksi ei rakenneta)

Logoksen uptake-herätysten tapaan (`logos/PROMPT.md`, `Uptake:`-rivit):
1. Tarkista w1:n raporteista (`grep -h '^Uptake: ' worlds/w1/reports/logos-*.md`), onko näitä jo yritetty.
2. Katso `hollowmark prompt worlds/w1 <hahmo>` trade-, faith- ja land-hahmoille: nimeääkö yö caravanserain, farmin tai ossuaryn, ja millä hinnalla (onko ×2 off-path näkyvissä)?
3. Kirjaa w1:n `state.json`:sta jokaisen kansan oikea rakennusjärjestys (rakennus, taso, kansa) ja vertaa sitä `climb.py`:n teoreettiseen halvimpaan järjestykseen. Ero kertoo, mitä näkymä ei tuo esiin.

## 6b. Tuhottu kansa ei putoa pelistä: maanpako, uusi kaupunki ja hyökkääjän hinta

Ossi: superaggressiivinen pelaaja ei saa lopettaa toisen peliä kolmen päivän jälkeen. Pelaaja ei saa kokea, että kaikki loppui, kun joku tuhosi kaiken. Ensi kaudella pelaajia on enemmän, joten tämä on samalla puuttuva koalitiojarru (EU4:n aggressive expansion ja coalitions). Pelissä ei ole tällaista vielä.

**Maanpako (exile)**
- Kun kansan koti kaatuu (koti vallattu tai tuhottu), eloon jääneet hahmot eivät kuole eivätkä katoa. Kansasta tulee pakolaisia.
- Pakolaiset voivat asettua liittolaisen kylään (asuvat siellä), mutta pysyvät oman kansansa lipun alla. He eivät liity liittolaisen faktioon. Pääkaupungin siirto on jo olemassa, joten sitä käytetään pohjana.
- Jos liittolaista ei ole, he lähtevät vapaaseen nodeen.

**Uusi kaupunki (refound)**
- Pakolaiset voivat perustaa uuden kaupungin vapaaseen nodeen **samalla tavalla kuin peli alkaa alussakin**.
- **Resursseja ei synny tyhjästä.** Aloituspakettia ei anneta. Kaikki kerätään alusta, ja mukana on vain se, mitä hahmot kantavat.
- **Suoja-aika:** uutta kaupunkia ei voi hyökätä muutamaan päivään (lähtöarvo 3 päivää), jotta sitä ei tuhota heti uudelleen.

**Hyökkääjän hinta (reputaatio ja casus belli)**
- Kansan tuhoaminen (tai kodin valtaus) laskee hyökkääjän relations-lukua **kaikkiin** kansoihin (§12, `docs/grand-strategy.md`), ei vain uhriin. Mitä aggressiivisempi kansa on (useita valtauksia lyhyessä ajassa), sitä isompi isku. Tämä antaa muille syyn liittoutua (kevyt koalitio).
- **Claim omiin maihin:** tuhotulla kansalla on pitkäaikainen (lähtöarvo koko kausi, harkittavana pysyvä) casus belli ja claim vanhoihin maihinsa, kuten EU4:n coret ja claimit. Sota niitä takaisin on aina oikeutettu, ja rauhanpöydässä alue palaa helpommin.
- Liittolaiset voivat käyttää claimia myös (sotatavoite uhrin puolesta), jolloin takuu (court @40) ja claim vahvistavat toisiaan.

**Valloittaja saa rakennukset:** kun hyökkääjä valtaa kaupungin, sen rakennukset siirtyvät hyökkääjälle (eivät tuhoudu). Tämä tekee valtauksesta houkuttelevan, ja claim (yllä) antaa uhrille syyn hakea ne takaisin.

**Aikataulut:** suoja-aika, claimin kesto ja reputaation haalistuminen päätetään myöhemmin. Ossin linja: ne voivat olla aika pitkiä.

**Avoimet:** kuinka iso on reputaatioisku, ja haalistuuko se ajan myötä? Onko claim pysyvä vai kauden mittainen? Mitä tapahtuu vankeina tai menetetyissä varastoissa olleelle tavaralle?

## 6c. Taistelu: buffivaihe ja ruudukko replaytä varten (idea)

> Huom. 30.11.: ruudukko on jo pelissä (`viewer/rules.md`: "field of squares (17 wide)"). Avoinna on buffivaihe.

Ossi: taistelussa voisi olla pre-buff-vaihe ja yksinkertainen ruudukko, jolla hahmot liikkuvat (Arena 5 -tyyliin). Tarkoitus on enemmän replay: pelaaja näkee, miten taistelu meni. Syvempi strategia (asemat jne.) voi tulla myöhemmin. Alkuun pidetään yksinkertaisena.

- **Buffivaihe ennen ensimmäistä kierrosta:** jokainen hahmo tekee yhden buffitoiminnon, esim. bardin sotalaulu (+hyökkäys), papin suojaus (−vahinko) tai maagin kirous vihollisen etulinjalle. Laulut ja loitsut (`content/spells.json`) saavat näin oikean tehtävän. Nyt bardit, papit ja maagit tekevät suorassa kahakassa vähän.
- **Ruudukko:** moottori pelaa liikkeet ja iskut pienellä ruudukolla. Tulos tallennetaan replayksi, jonka `viewer/fight.js` toistaa.
- **Mallin päättelyä käytetään vähän:** malli tekee valinnan vain alussa (buffi) ja ratkaisevassa kohdassa (karkuun juokseminen, antautuminen). Pakeneminen ja antautuminen ovat jo olemassa (`src/combat.rs`: `flee`, `Yielded`), ja niitä voi laajentaa. Kaikki muu on moottoria, joten taistelu pysyy halpana ja nopeana (AGENTS.md: kevyt moottori).
- Huomio: `combat.rs`:n kommentin mukaan w1:n veteraanien taistelut päättyivät kahdessa kierroksessa, ennen kuin kukaan ehti paeta tai antautua. Ruudukko ja buffivaihe pidentävät taistelua luonnostaan.
- Ossi katsoo tämän tarkemmin kotona. Tämä ei ole vielä toteutusjärjestyksessä.

## 7. Toteutusjärjestys

1. ✅ **Balanssikorjaukset B1, B2, B3 (regen 5 → 12, max 40) ja B4** live 30.11.2026.
1. ~~Balanssikorjaukset B1, B3 ja B4~~ (content-muutoksia, pieniä). Kokeile `scripts/lab.sh`:lla ja vie `gate.sh`:n kautta.
2. **Uptake-selvitys §6** (caravanserai, farm, ossuary).
3. **Polkuhinnan porrastus §4** (`src/state.rs`). Testi säännölle "neljäs polku maksaa ×4", koska se on helppo rikkoa huomaamatta.
4. **Kytkinmekaniikka §2:** ensin yksi kytkin päästä päähän (war: **mercenaries**, rank 30), sitten loput.
5. **War-tikkaat**, sitten **faith**, **trade**, **craft** ja **land** (näissä ei tarvita uutta näkyvyyttä).
5. ✅ War-, faith-, trade-, craft- ja land-tikkaat live 30.11.2026 (481419bb, 93e6506c, fb848f7e).
6. ✅ **Maanpako, uusi kaupunki ja hyökkääjän hinta §6b** live 30.11.2026 (f81c5dff). Lähtöarvot: koti kaatuu (10 päivän valtaus) vasta, kun kansalla ei ole muuta maata, myös eloon jääneiden ollessa elossa. Valloittaja saa kodin, rakennukset, varaston ja kassan; pakolaiset siirtyvät lähimpään vapaaseen nodeen liittolaisen kodin vierestä (tai vanhan kodin), mukanaan vain se, mitä kantavat. Suoja-aika on **540 pelipäivää** (noin 3 oikeaa päivää w1:n tahdilla, 183 pelipäivää per oikea päivä): kukaan muu ei vahingoita siellä kansan väkeä, varastoa tai rakennuksia (kuten passin maalla), minionit eivät ryöstä eikä kotia vallata. Maanpaossa seat-vipu siirtää kodin mihin tahansa vapaaseen nodeen, jossa on tontti (suoja alkaa alusta); oman katon rakentaminen päättää maanpaon. Claim vanhaan kotiin on **pysyvä niin kauan kuin kansa elää** (kausi on täysi restart, joten käytännössä koko kausi); liittolaiset voivat käyttää sitä sodan syynä (`World::claimed`), ja liittolaisen voittama sota palauttaa kodin uhrille. Maine-isku: jokainen muu kansa −20 valtaajaa kohtaan jokaisesta kodista, jonka se on vallannut 1 800 päivän sisällä (−20, −40, −60), uhri −100, eivätkä kaunat valtaajaa kohtaan haalistu sinä aikana. Ei vielä: pakolaiset eivät asu liittolaisen kylässä samassa nodessa (koti on aina oma node, koska moottori olettaa yhden kansan per koti), vangeille ja kadonneille varastoille ei erillistä sääntöä.
7. ✅ **Näkyvyys ja fog §0.9** live 30.11.2026 (1ecb18cb): muiden kansojen väliset relations, warmed ja wrongs pois sivustolta, MCP:stä ja Logoksen näkymästä (yöprompti näytti jo vain omat); omien hahmojen kuulemat huhut lyhyinä riveinä 🕯 What your folk know -lohkossa löydösten (intel) rinnalla. Ei vielä: automaattinen huhu salaisesta sopimuksesta ("Vel and the Pact signed something in secret"); markkinoiden hinnat näkyvät yhä kaikille.
8. ✅ **Court ja shadow rankkiin 50** live 30.11.2026: yleinen rakennuskenttä `powers` (state::power, World::holds_power). Court: embassy 20 (näkee muiden suhteet), chancery_of_seals 30 (salaiset sopimukset sinetöity, cipher murtaa vain osan), hall_of_guarantees 40 (uudet vivut **takuu** ja **embargopyyntö**, `court`-vipu), congress_hall 50 (uskollisuus poachia vastaan). Shadow: rumour_mill 15 (huhu kahdesta kansasta heikentää niiden suhdetta), smugglers_route 20 (kauppa huonosta suhteesta tai shunnauksesta suljetuilla markkinoilla), sleeper_house 30 (verkko ≥30 tuo salaiset sopimukset löydöksinä), forgers_chancery 40 (spy-vipu `slander`), shadow_council 50 (spy-vipu **poach**: 14 päivän tarjous loikata ilman takaajaa). Ei vielä: rauhanvälitys, pidemmät sopimukset, suhteiden nopeampi palautuminen, court-paikkamäärät.

## 8. Avoimet kysymykset

- Saavatko kaikki polut kytkimiä vai vain osa? Ossi: "pitää selvitellä".
- Mitkä court-kyvyistä kuuluvat tradelle (embargo) ja mitkä courtille? Mahdollisesti yhdistelmä.
- Black Libraryn renown (B2).
- Kytkimien kääntäminen ilman pelaajaa: neuvosto, despootti vai pysyykö pois päältä?
