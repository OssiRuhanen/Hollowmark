# Alueet, tuotanto ja kansan kauppa: rakennussuunnitelma (8.11.2026)

Suunta ja päätökset ovat dokumentissa docs/grand-strategy.md (kohdat 9–17). Tämä on rakennussuunnitelma niistä kolmesta ensimmäisestä palasta: alueiden tuotanto, laajentuminen ja kansan karavaanit ja markkinat. Warscore, relations ja vakoilu tulevat myöhemmin omina suunnitelminaan.

## Periaatteet

- **Moottori tekee työn, malli päättää suunnan.** Minion-työntekijät, tuotanto, kuljetus ja hinnat pyörivät ilman mallikutsuja. Council, pelaaja ja MCP säätävät painotuksia ja reittejä.
- **Simulaatio, ei bonuksia.** Tavara syntyy työstä, kulkee kärryissä ja maksaa sen, mitä markkina maksaa. Uutta rahaa ei luoda.
- **Tämä maailma, ei uusi (käyttäjä 8.11.).** Muutetaan w1:n olemassa olevaa karttaa, contentia ja tilaa. Mitään ei viedä liveen pitkään aikaan: työ tehdään omassa haarassa `regions` (worktree `../hollowmark-regions`), jota ei pushata mainiin ennen kuin käyttäjä niin päättää. Haaraan rebasetaan main säännöllisesti, koska Logos muuttaa contentia lähes päivittäin. Kokeilut ajetaan `scripts/lab.sh`:lla w1:n kopioilla (`worlds/lab/regions-*`), ei julkaista.
- **Pienet kosketuspinnat.** Koska haara elää pitkään, uusi koodi pidetään omissa funktioissaan ja mahdollisuuksien mukaan uudessa moduulissa (`src/economy.rs`), jotta rebaset eivät törmää jatkuvasti.
- **Kevyt moottori.** Tuotanto lasketaan kerran tunnissa rakennusta kohti, kuljetus ja markkina kerran tunnissa kärryä ja markkinaa kohti. Historiaa ei lueta.

## Vaihe 0: w1:n kartta esiintymiksi

- **Luokittelu** w1:n 65 paikan resursseille (content/world.json):
  - **Villit luonnonvarat** jäävät käsin kerättäviksi: marjat, yrtit, kala, vesi, tammenterhot, sienet, raaka liha.
  - **Esiintymät** saavat `"deposit": true`: rautamalmi, kivi louhoksissa ja kaivoksissa, tukkipuu, savi, galena, tähtirauta, granaatti, helmet, hautakulta ja wyrm_scale. Käsin niistä saa vähän (hours_per_unit ×4).
  - Mikä on kumpaakin (puu metsässä: risut käsin, tukit rakennuksella), päätetään yksi kerrallaan.
- **Harvinaiset:** w1:ssä ne ovat jo harvoissa paikoissa (Starfall, Garnetthroat, Pearlshoals, Leadgill…). Tarkistetaan, onko jokin liian yleinen, ja piilotetaan löytämättömät (`found: false` on jo olemassa).
- **Tila:** paikan resurssit synkataan contentista ladattaessa (`sync_rules`), joten `deposit`-lippu tulee w1:n kopioon ilman käsityötä. Jos ei tule, käytetään jq-filtteriä labin alussa.
- **W1:n nykyiset tuotantorakennukset** (stone pit, coppice, weir… 17 lajia) saavat `works`-määrittelyn vaiheessa 1. Ne ovat valmiina työpaikkoina heti.
- **Mittari:** lab-kopio, scripted 48 tickiä, ja kuinka paljon keräyksiä jää jäljelle.

### Luokittelu (8.11. ilta)

W1:n 65 paikassa on 47 resurssia. Viimeisten noin 400 000 tapahtuman aikana kerättiin noin 25 000 kertaa: eniten vettä (34 700), vehnää (24 500), puuta (26 500), kalaa (21 300), kiveä (15 800) ja hunajaa (11 000). Malmia, savea ja muita esiintymiä kerättiin vähän.

- **A. Villit, kerätään käsin kuten nyt:** vesi, marjat, yrtit, kala, riista, tammenterhot, sienet, kärpässieni, suola, luut (Vel'in talouden pohja).
- **B. Esiintymät** (`deposit`, käsin ×4 hitaammin, kunnolla rakennuksella): rautamalmi, louhoskivi, savi, galena, tähtirauta, granaatti, tukkipuu, sydänpuu, hiili. Rauta on tarkoituksella pullonkaula (17.10.), joten kaivosten tuotanto kalibroidaan niin, että rautaa saa enemmän vain se, joka pitää kaivoksia.
- **C. Viljely ja karja, olemassa olevat rakennukset muuttuvat työpaikoiksi:** farm, flax_field, apiary, coop, byre, fold, nightshade_bed, physic_garden, weir, trapline, coppice, stone_pit, charcoal_kiln.
- **D. Aarre- ja ryöstöpaikat, ei kosketa:** kruunu, peruskirjat, kätköt, Red Handin miekat ja harkot, proomun tavarat, salakuljettajien tavarat, valaan ambra, hylyt, wyrmin suomut, hautakulta.

**Harvinaiset kahteen paikkaan** (käyttäjä: "ei jää ihan lukkoon"), kartan eri laidoille:

| Tavara | Paikat | Muutos |
|---|---|---|
| tähtirauta | Starfall, Starwatch | pois Downsista |
| granaatti | Garnetthroat, Splitcrag | pois Sunderscarpista |
| galena | Leadgill, Sunderscarp | uusi paikka Sunderscarp |
| helmet | Pearlshoals, Mirelake (makean veden helmet) | uusi paikka Mirelake |
| sydänpuu | Elderholt, Oakmoss | uusi paikka Oakmoss |
| tukkipuu | Oakmoss, Elderholt (hylyt jäävät ryöstöksi) | |

**Ehdotuksina, käyttäjä ei vielä päättänyt:**
- **Puu:** metsässä käsin ×2 hitaammin, coppice antaa kunnon määrän.
- **Kivi:** louhokset ja kaivokset (Quarry, Gullcliff, Delving, Redscar, Deepstair…) ovat esiintymiä, tienvarsikivi (Eastroad, Downs, Barrow) jää villiksi pieninä määrinä.
- **Vehnä:** peltojen villi sato pienenee ja farm ruokkii. Tämä on riskein muutos, koska kyse on ruoasta.

### W1:n maa nyt: yksi kansa omistaa melkein kaiken

Tilanne tickillä 122 503, omistetut paikat ja elävät jäsenet:

| Kansa | Paikkoja | Eläviä jäseniä |
|---|---|---|
| Brotherhood of Thieves | 49 | 5 |
| The Black Library | 8 | 8 |
| The Crimson Pact | 7 | 11 |
| Ashford | 5 | 2 |
| ei kenenkään | 4 | |
| wyrm | 1 | |

Brotherhood omistaa lähes kaikki harvinaiset ja kaikki kaivokset Redscaria lukuun ottamatta. Jos maa määrää, kuka saa rakentaa tuotantoa, Brotherhoodilla on monopoli heti alussa. Ratkaistava ennen vaihetta 2. Vaihtoehdot:

- **a)** Siirtymässä maa jää vain sinne, missä kansalla on claims- tai tuotantorakennus. Loput vapautuvat.
- **b)** Maa pysyy, mutta palkat ja ylläpito tekevät 49 paikan pitämisestä viidelle mahdotonta. Tuotantoa ei synny ilman työntekijöitä, joten maa on arvotonta, kunnes joku miehittää sen.
- **c)** Maa pysyy, ja sota ratkaisee.

**Päätetty a (käyttäjä 8.11.).** Vaiheen 2 siirtymässä kansan maaksi jää koti ja ne paikat, joissa kansalla on etuvartio (claims) tai tuotantorakennus. Muut vapautuvat. Huom: w1:ssä on jo `held`-resursseja (esim. Oakmossin tukit), joita saa kerätä vain maan omistaja ja sen liittolaiset. Se on saman ajatuksen esiaste.

## Vaihe 1: tuotantorakennus ja työntekijät

**Content.** Rakennus saa kentän `works`:

```json
"iron_mine": { "cost": {...}, "needs_land": "iron_ore",
  "works": { "item": "iron_ore", "per_hour": 1.0, "jobs": 3, "skill": "mining" } }
```

**Tila.** Uusia kenttiä ei juuri tarvita. `Building.stash` on rakennuksen varasto ja `Building.wage` palkka tunnilta. Minion saa uuden käskyn `Order::Work { building: u64 }`.

**Tuotanto (kerran tunnissa).** Jokainen työntekijä, joka on rakennuksen paikalla, tuottaa `per_hour × kerroin` rakennuksen varastoon. Hahmon kerroin tulee taidosta (sama käyrä kuin keräyksessä), minionin kerroin on sen `gather_rate`. Esiintymä voi ehtyä tai uusiutua kuten nyt (`Resource.building` kytkee jo varannon rakennukseen).

**Hahmo töissä.** Päivän vaihtoehto "work at the iron mine (3c an hour, mining)" näkyy vain, kun hahmo on paikalla tai paikka on lähellä ja hänen ammattinsa sopii. Steady work toistaa työtä, kunnes jotain tapahtuu. Hahmo saa taitoa samalla tavalla kuin keräyksestä ja palkan omistajalta tai kassasta.

**Minionit moottorin kautta.**
- Kerran tunnissa kansan joutilaat minionit (Idle, eivät Guard, Hold tai Patrol) täyttävät vapaat työpaikat kansan painotuksen mukaan, lähimmästä alkaen.
- Kun palkkaa ei voi maksaa tai painotus muuttuu, moottori siirtää ne muualle.
- Nykyinen `Order::Gather` jää, mutta Work korvaa sen tässä maailmassa.

**Painotus.** Uusi kenttä `Faction.produce: BTreeMap<String, i8>` (tavara → −1 vähemmän, 0, +1 enemmän). Sen asettavat:
- council-motio `produce`
- sivuston Trade-näkymä
- MCP-työkalu `set_production` (sivuston ja MCP:n pariteetti)

Oletus on, että kaikki tuottavat ja kansan varaston tarve (`stock_plenty`, joka on jo olemassa) hillitsee ylituotantoa.

**Palkka on ylläpito.** Kerran tunnissa työntekijälle maksetaan:
- hahmolle `wage` rakennuksen omistajalta tai kansan kassasta
- minionille sen nykyinen keep (kerran päivässä, kuten nyt)

Jos palkka jää maksamatta, työ loppuu ja hahmolle tulee palaute. Rahaa ei synny eikä katoa, se vain siirtyy kassasta hahmoille.

**Mitä näkyy:**
- **Yö (councilin jäsen):** yksi rivi "Your lands make a day: iron ore 24 (Redscar mine: 2 skeletons, Aki), wood 30 … ; wages 40c a day, treasury lasts 90 days."
- **Päivä:** vain työvaihtoehto, kun se koskee hahmoa. Esiintymien keräysrivit lyhenevät, kun käsin saa vähän.

## Vaihe 2: etuvartio ja maa

- **Content:** rakennus, jolla on `"claims": true` (etuvartio, watch post).
- **Sääntö** (claim_lands, kerran päivässä): omistamaton paikka tulee kansan maaksi, kun siellä on kansan claims-rakennus ja paikka on tien päässä kansan maasta. Se korvaa kahden rakennuksen säännön vain maailmoissa, joissa jokin rakennus on `claims` (w1 jatkaa vanhalla).
- **Tuotantorakennuksen** (`works`) saa rakentaa vain oman kansan maalle.
- **Ylläpito** tulee palkoista (vaihe 1). Erillistä aluemaksua ei ole. Etuvartiossa voi olla vartija, joka on minion Guard- tai Hold-käskyllä.
- Miehitys ja polttaminen toimivat kuten nyt. Poltettu kaivos ei tuota.

## Vaihe 3: kansan karavaanit

- **Kiertävä karavaani pois:** w1:n `caravan.json`-reitti tyhjennetään haarassa. Sen kukkaro (~30 000) jaetaan markkinoiden alkukassoiksi (vaihe 4), joten rahaa ei synny eikä katoa.
- **Tila.** `Faction.wagons: Vec<Wagon>`. Wagon sisältää kentät `id`, `place`, `route: Vec<String>`, `cargo: Bag`, `capacity`, `speed`, `guards` ja `busy_until`.
- **Karavaanin rakentaminen.** Kärry tehdään reseptillä tai rakennuksella kotona, ja päivitykset nostavat kantokykyä, nopeutta ja vartijoita. Kolmio on tasapainossa niin, että isompi kantokyky tekee kärrystä hitaamman.
- **Reitti.** Pelaaja tai MCP asettaa sen Trade-näkymästä, council motiolla `route`. Oletus on, että kärry kiertää kansan tuotantorakennukset ja tuo niiden varastot kotiin.
- **Kerran tunnissa:**
  - Kärry liikkuu (sama travel kuin minioneilla).
  - Rakennuksella se ottaa varaston kyytiin.
  - Kotona se purkaa kuorman kansan varastoon.
  - Markkinalla se myy ja ostaa (vaihe 4).
- **Ryöstö.** Kärry on kohde samaan tapaan kuin ambush tai raid. Vartijat taistelevat, ja voittaja vie kuorman. Warscore saa myöhemmin pisteitä ryöstetyistä kärryistä.
- **Palaute:**
  - kansan yöhön yksi rivi ("Your wagons brought home 40 iron ore, sold 20 bread at Vel's market for 64c")
  - herätteet councilille vain, kun kärry ryöstetään tai jää tyhjäksi

## Vaihe 4: markkinat

- **Tila.** Jokaisella kansan kodilla on markkina (`Place.market: Option<Market>`), jossa on `stock: Bag` ja `purse: u32`.
- **Raha.** Purse alustetaan kerran kiertävän karavaanin kukkarosta, eikä se täyty itsestään. Raha liikkuu vain ostajilta myyjille.
- **Hinta.** Hinta tulee tavaran arvosta ja markkinan varastosta. Sama muoto kuin karavaanin nykyinen `caravan_pays`: hinta puolittuu `depth`:n välein, kun varastoa on enemmän. Myyntihinta on ostohinta × 1,5. Kysyntä näkyy siinä, että ostetut tavarat vähentävät varastoa ja nostavat hintaa.
- **Kulutus.** Markkina kuluttaa joka päivä vähän ruokaa ja perustavaraa kaupungin "väen" tarpeisiin. Tämä on nielu, joka pitää hinnat elossa (ks. grand-strategy, nielut).
- **Kuka käy kauppaa:**
  - Kärryt myyvät reitin markkinoille sen, mikä on kansan painotuksessa ylijäämää, ja ostavat sen, mikä puuttuu.
  - Hahmot voivat myydä ja ostaa markkinalla nykyisillä buy- ja sell-verbeillä, jotka kohdistuvat karavaanin sijaan markkinaan.
  - Kojut ja hahmojen keskinäinen kauppa jäävät.
- **Pääsy.** Vieraan kansan markkinalle pääsee, ellei se ole sodassa tai shun-asenteessa. Myöhemmin relations-luku ja tullit säätävät tätä.

## Testaus

- Jokaiselle vaiheelle testi vain säännöstä, joka hajoaa helposti hiljaa: palkka ilman kassaa pysäyttää työn, minion ei jätä Guard-käskyä töihin, kärry ei kanna yli kapasiteetin, markkina ei maksa yli kukkaronsa.
- Scripted 48–200 tickiä w1:n lab-kopiossa:
  - tuotanto per päivä
  - joutilaat minionit
  - kassan kulku
  - hinnat
  - simulaatioaskel millisekunneissa
- Sitten malliajo `scripts/lab.sh`:lla w1:n kopiossa ja health:
  - mitä hahmot tekevät, kun keräys vähenee
  - työn osuus
  - kärryjen ryöstöt
  - päiväpromptin mediaani

## Avoinna

1. Paljonko käsin saa esiintymistä? Aloitetaan ×4 hitaammalla ja katsotaan.
2. Mitä hahmo, jonka ammatti oli keräys, tekee alkupelissä ennen rakennuksia? Villit luonnonvarat riittävät alkuun, ja ensimmäinen kaivos on ehkä halpa.
3. Markkinan kukkaron koko ja kulutus: nämä ovat kalibrointia scripted-ajoissa.
4. Kärryn rakentamisen hinta ja päivitysten tasot.
5. Saako kansa ilman pelaajaa automaattisen reitin, vai vain oletuksen "tuo kotiin"? Aloitetaan oletuksella.

## Tila (8.11.2026 ilta, haara regions)

- **Vaihe 0 tehty.**
  - Esiintymät ovat käsin ×4 hitaampia.
  - Louhosten ja kaivosten kivi on ×4 hitaampaa (Quarry, Gullcliff, Delving, Deepstair, Redscar, Garnetthroat, Leadgill). Rauniot, kivikasat ja tienvarsikivi jäävät villeiksi.
  - Metsien puu on ×2 hitaampaa.
  - Villin vehnän määrä ja kasvu on puolitettu (Fields, Saltgrass, Sunkmeadow, Reevesluice). Sinetöidyt aitat ennallaan.
  - Harvinaiset ovat kahdessa paikassa.
- **Vaihe 1, ensimmäinen osa tehty.**
  - Uudet tuotantorakennukset esiintymille: iron_mine, clay_pit, lead_mine, star_shaft, garnet_cut.
  - Moottori laittaa kansan joutilaat työläisminionit (ne, joilla on `gathers`-lista: louhija, renki, luuranko) töihin lähimpään oman kansan tuotantorakennukseen. Ehdot: rakennuksessa on tuotettavaa, kansan varasto tarvitsee tavaraa, ja paikkoja on kaksi tasoa kohden (`JOBS`). Sotilaat eivät mene töihin.
  - Paikalla minion käyttää oman kansan rakennusta ennen paljasta maata.
  - Testi `idle_labourers_go_to_work_their_peoples_mine`.
- **Scripted 96 h w1:n kopiolla:** tick 0,1–0,3 s. Pactin renki meni farmille ja lopetti, kun varastossa oli tarpeeksi. Ashfordin neljä louhijaa jäivät joutilaiksi, koska Ashfordilla ei ole louhosta tai metsää (vain mehiläistarhat ja ossuaryt). Tämä on oikein. Raja "tarpeeksi" (`STOCK_ENOUGH` = 30) on matala, ja markkinat muuttavat sen myöhemmin.
- **Painotus ja yörivi tehty (3238597).**
  - `Faction.produce` (more/less tavaroittain). Postilaatikossa uusi laji `produce`: `iron_ore=more|less|normal`.
  - "More" lähettää työläiset ensin sinne ja jatkaa työtä yli varaston "tarpeeksi"-rajan, kunnes varasto on täynnä. "Less" pitää työläiset poissa.
  - Kansan jäsenet näkevät yöllä yhden rivin: mitkä rakennukset ovat töissä ja montako työläistä niissä on, mitkä kaipaavat käsiä, mitkä seisovat koska varastossa on tarpeeksi, montako työläistä on joutilaana ja mitä ääni toivoo.
  - Wiki päivitetty.
- **Vaiheesta 1 puuttuu:**
  - Factions-välilehden painotusnapit (viewer) ja MCP-työkalu `set_production` (sivuston ja MCP:n pariteetti)
  - council-motio kansoille ilman pelaajaa
  - palkat hahmoille
  - hahmon työvaihtoehto, joka nyt on tavallinen keräys rakennuksen resurssista

### Labi regions1 (8.11. ilta)

48 tickiä w1:n kopiolla (tick 123 008), Luna päivä, Sol yö, 596 päätöstä.
- **Tulos:** 0 rakennusta, kukaan ei suunnitellut kaivosta. W1:ssäkin valmistuu vain noin 1 rakennus sessiossa.
- **Kerätty:** rautaa ja tähtirautaa ei lainkaan. Kiveä 9, puuta 23, vehnää 71, vettä 66.
- **Mihin aika meni:** crafteja 18 / 100 päätöstä (w1 1309–1310 noin 13–16), keräyksiä 9,6 / 100 (w1 noin 11–14).
- **Epäonnistumiset:** 7 % (w1 4–5 %, mutta labissa oli pelkkä Luna).
- **Päiväpromptin mediaani:** 13,9 k.
- **Syy:** yö mainitsi kaivokset vain tunnisteina 70 rakennuksen listassa (`iron_mine`). Tiivistetty yörivi oli pudottanut vihjeen siitä, mitä joutilaat työläiset voisivat tehdä.
- **Korjaus:** yörivi nimeää joutilaille työläisille enintään kolme rakennettavaa työtä, lähin ensin, paikan ja hinnan kanssa. Esimerkki (Ashford): "They could work a coppice at Greenwood (wood; 80 plank, 10 iron tools), or an iron mine at Mirelake (…), or a star shaft at The Starfall Hollow (…)."
- **Seuraavaksi:** pidempi labi (vähintään 96 tickiä), koska rakentaminen vie päiviä.

## Testaus käsin (valmis 8.11.)

Paikalliseen, julkaisemattomaan maailmaan voi nyt kuiskata ja säätää vipuja ilman sivustoa. `hollowmark mail` käyttää samaa koodia kuin sivuston postilaatikko (`site::apply_message`).

```sh
cd ../hollowmark-regions
scripts/lab.sh regions2 24            # w1:n kopio worlds/lab/regions2, 24 tickiä tällä koodilla
# kun ajo on päättynyt (tail -f ../hollowmark/worlds/lab/regions2/run.err):
L=../hollowmark/worlds/lab/regions2
./target/release/hollowmark mail $L raivo whisper "Lay an iron mine at Mirelake and set our quarrymen to it."
./target/release/hollowmark mail $L raivo produce "iron_ore=more"     # more | less | normal
./target/release/hollowmark prompt $L raivo --night | grep -o "Your people's works.*"
scripts/lab.sh regions2 48            # sama labi jatkuu
./target/release/hollowmark health $L
```

- Postia ei saa laittaa, kun labi on käynnissä, koska ajo tallentaa tilan päälle.
- Lajit ovat samat kuin sivustolla: whisper, path, course, share, patrol, produce, stance, toward, levy, motion (JSON) ja muut.
- Seurattavaa:
  - `grep minion_work $L/events.jsonl`: työläiset menevät töihin.
  - Laskeeko joku kaivoksen perustukset, ja mitä yörivi sanoo ennen ja jälkeen.

## Tila 8.11. myöhään: vaiheet 0–4 tehty (haara regions, ei pushattu)

- **Vaihe 2 (57525bc).**
  - Etuvartio (watch post, watchtower, lookout) ottaa vapaan paikan, kun tie yhdistää sen kansan maahan tai kotiin. Kahden rakennuksen sääntö on poistettu.
  - Esiintymän tuotantorakennus vain omalle maalle. Yörivi kertoo, missä etuvartio tarvitaan ensin.
  - Maa palautettiin kerran (päätös a): w1:n kopiossa Brotherhood 49 → 1, vapaana 64/74.
- **Vaiheet 3–4 (af4a169), `src/economy.rs`.**
  - Markkina jokaisessa kodissa: oma varasto ja kukkaro. Kukkarot ja varastot ovat puolet vanhan karavaanin kukkarosta ja varastosta, jaettuna. Karavaanin reitti on tyhjä, joten vaunut eivät enää kierrä, mutta veneet tulevat yhä Smugglers' Stairiin.
  - Hinta laskee varaston kasvaessa, myyntihinta on 1,5× ostohinta, ja kaupunkilaiset kuluttavat 5 % joka aamu. Rahaa ei synny.
  - Hahmon verbi `market` (sell, buy) yhdellä kutsulla.
  - Kärry syntyy, kun tilt_wagon on kotivarastossa (enintään 3). Moottori ajaa kärryt:
    - hakee etätöiden varastot kotiin; työläinen jättää kuorman työn varastoon, kun kansalla on kärry
    - myy ylijäämän (yli 300) markkinalle, joka maksaa siitä eniten, ei alle puolen arvon
    - ostaa sitä, mitä kotona olevat työmaat kaipaavat
  - Vivut postilaatikosta: `trade` (iron_ore=buy 40 / wood=sell 100 / wood=off; kun yksikin sääntö on asetettu, oletussäännöt eivät enää päde), `route` (1=mirelake,smugglers; tyhjä palauttaa moottorin oman reitin), `wagon` (1=capacity|speed|guards; maksetaan kotivarastosta: handcart, horse, sword + leather armor).
  - Sodassa oleva vihollinen ryöstää kärryn, jos sillä on paikalla Hold- tai Patrol-minioneita tai patrol-hahmoja ja se on vahvempi.
  - Yörivi kärryistä.
- **Testit ja ajot:**
  - Testit markkinalle, kärryille ja ryöstölle, yhteensä 393. `scripts/gate.sh worlds/w1` menee läpi.
  - Skriptattu 96 h w1:n kopiolla: tick enintään 0,3 s. Kärryt jakautuivat neljälle markkinalle, ja Brotherhood osti lankkuja quarteriinsa.
- **Ei tehty:**
  - palkat hahmoille
  - council-motiot produce- ja trade-säädöille (NPC-kansat käyttävät oletuksia)
  - sivuston ja MCP:n napit
  - warscore, relations ja vakoilu (grand-strategy.md)
  - rebase mainiin (haara on mainista 8.11. illalla)

### Huomisen testiin lisää

```sh
H=./target/release/hollowmark; L=../hollowmark/worlds/lab/regions2
$H mail $L beard trade "iron_ingot=buy 40"       # Pactin kärryt ostavat rautaharkkoja
$H mail $L beard route "1=bloodbriar,ashford"     # kärry 1 kiertää nämä
$H mail $L beard wagon "1=guards"                 # vaatii miekan ja nahkapanssarin kotivarastossa
jq '.factions.the_crimson_pact.stockpile.tilt_wagon=1' $L/state.json > /tmp/s && mv /tmp/s $L/state.json   # lahjoita kärry, jos haluat nopeasti
grep -E '"(wagon|wagon_robbed|market_open|minion_work)"' $L/events.jsonl | tail
```


## Tila 10.11.2026: haara `map` (worktree `../hollowmark-map`, ei pushattu)

Regions-työ jatkuu haarassa `map`, joka on `regions` rebasettuna mainin päälle (10.11.) ja sen päälle tehty työ. Haara `regions` itse on vanhassa kannassa.

- **Palkat (tehty).** Hahmo, joka tekee työtä kansansa omassa esiintymän tuotantorakennuksessa (`needs_land`), saa rakennuksen palkan tunnilta kansan kassasta, ja tuotos menee kansan varastoon. Jos kassa ei riitä, hän pitää tuotoksen.
- **Kärryt kulkevat teitä kartalla (tehty).** `Wagon.way` ja `set_out`.
- **Paikallinen postilaatikko (tehty).** `hollowmark serve` ottaa viewerin lähettämät viestit (`mail.jsonl`), ja seuraava pelattu tunti soveltaa ne. Kansan id on sen koodi Players-välilehdellä, `keeper` on ylläpitäjän.
- **Käyttöliittymä (tehty).** Kartalla valtakuntapaneeli (`viewer/realm.js`): Economy (produce, rates, course), Trade (kärryt, reitti klikkaamalla paikkoja, varustelu, osto- ja myyntisäännöt, markkinoiden hinnat), Diplomacy, War, Spies, People. Kaikki menee postilaatikon kautta.
- **Warscore, relations ja vakoilu (tehty):** ks. docs/grand-strategy.md, kohta 18.
- **Council asettaa vivut motioneina (tehty 10.11.).** `Motion::Lever`: produce, trade, route, wagon, spy ja war_aim, teksti `rule`-kentässä muodossa what=how; yksi funktio (`economy::lever`) palvelee postilaatikkoa ja councilia, ja motion kokeillaan maailman kopiolla ennen kuin se menee äänestykseen. Yön rivi nimeää vain ne vivut, joihin kansalla on jotain liikutettavaa. Pelaajan kansa: ääni asettaa suoraan kartalta ja council voi myös; viimeisin asetus jää voimaan.
- **Auki:** menevätkö produce- ja trade-säädöt councilin päätettäviksi (käyttäjä 10.11.: pidetään auki; nyt pelaaja asettaa ne suoraan ja NPC-kansat ajavat oletuksilla). MCP-työkalut samoille vivuille (sivusto = MCP -pariteetti). Worker (peili) ei vielä tunne uusia viestilajeja `spy` ja `war_aim`.
