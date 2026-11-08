# Alueet, tuotanto ja kansan kauppa: rakennussuunnitelma (8.11.2026)

Suunta ja päätökset ovat dokumentissa docs/grand-strategy.md (kohdat 9–17). Tämä on rakennussuunnitelma niistä kolmesta ensimmäisestä palasta: alueiden tuotanto, laajentuminen ja kansan karavaanit ja markkinat. Warscore, relations ja vakoilu tulevat myöhemmin omina suunnitelminaan.

## Periaatteet

- **Moottori tekee työn, malli päättää suunnan.** Minion-työntekijät, tuotanto, kuljetus ja hinnat pyörivät ilman mallikutsuja. Council, pelaaja ja MCP säätävät painotuksia ja reittejä.
- **Simulaatio, ei bonuksia.** Tavara syntyy työstä, kulkee kärryissä ja maksaa sen, mitä markkina maksaa. Uutta rahaa ei luoda.
- **W1 ei muutu.** Kaikki uusi kytketään contentiin: rakennus tuottaa vain, jos sen määrittelyssä on `works`, ja kansan karavaanit ja markkinat ovat olemassa vain maailmassa, jonka content niin sanoo. Koodi menee mainiin normaalisti gaten kautta, mutta w1:n content ei käytä sitä.
- **Kevyt moottori.** Tuotanto lasketaan kerran tunnissa rakennusta kohti, kuljetus ja markkina kerran tunnissa kärryä ja markkinaa kohti. Historiaa ei lueta.

## Vaihe 0: oma maailma ja kartta

- Uusi content-hakemisto, esim. `content/realm/`. Siinä on oma `world.json` (kartta, kansat, esiintymät) ja omat `buildings.json` ja `caravan.json`. Muut tiedostot (items, recipes, creatures…) linkitetään yhteisestä contentista symlinkeillä, jotta 611 reseptiä ei kopioida. Ajetaan `hollowmark --content content/realm new worlds/realm`.
- **Kartta suunnitellaan tätä varten:**
  - Villit luonnonvarat (marjat, yrtit, kala, risut, vähän kiveä ja vettä) ovat laajalti, ja niitä kerätään käsin.
  - Esiintymät (`"deposit": true` ResourceDefissä): malmit, louhittava kivi, tukkipuu, savi ja harvinaiset. Käsin niistä saa vähän (esim. hours_per_unit ×4). Kunnon tuotanto tulee rakennuksesta.
  - Harvinaiset (tähtirauta, granaatti, helmet, hautakulta…) ovat kukin vain yhdessä tai kahdessa paikassa ja piilossa (`found: false`, joka on jo olemassa), kunnes joku käy paikalla.
  - Kansoja on 4–5. Kotien välissä on vapaata maata, ja harvinaisimmat esiintymät ovat kahden kansan välissä.
- Mittari: `--brain scripted --ticks 48` toimii uudella kartalla, ja prompt-komento näyttää järkevän näkymän.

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

- **Kiertävä karavaani pois:** realm-maailman `caravan.json` on tyhjä.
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
- **Raha.** Purse alustetaan maailmaa luotaessa contentista, eikä se täyty itsestään. Raha liikkuu vain ostajilta myyjille.
- **Hinta.** Hinta tulee tavaran arvosta ja markkinan varastosta. Sama muoto kuin karavaanin nykyinen `caravan_pays`: hinta puolittuu `depth`:n välein, kun varastoa on enemmän. Myyntihinta on ostohinta × 1,5. Kysyntä näkyy siinä, että ostetut tavarat vähentävät varastoa ja nostavat hintaa.
- **Kulutus.** Markkina kuluttaa joka päivä vähän ruokaa ja perustavaraa kaupungin "väen" tarpeisiin. Tämä on nielu, joka pitää hinnat elossa (ks. grand-strategy, nielut).
- **Kuka käy kauppaa:**
  - Kärryt myyvät reitin markkinoille sen, mikä on kansan painotuksessa ylijäämää, ja ostavat sen, mikä puuttuu.
  - Hahmot voivat myydä ja ostaa markkinalla nykyisillä buy- ja sell-verbeillä, jotka kohdistuvat karavaanin sijaan markkinaan.
  - Kojut ja hahmojen keskinäinen kauppa jäävät.
- **Pääsy.** Vieraan kansan markkinalle pääsee, ellei se ole sodassa tai shun-asenteessa. Myöhemmin relations-luku ja tullit säätävät tätä.

## Testaus

- Jokaiselle vaiheelle testi vain säännöstä, joka hajoaa helposti hiljaa: palkka ilman kassaa pysäyttää työn, minion ei jätä Guard-käskyä töihin, kärry ei kanna yli kapasiteetin, markkina ei maksa yli kukkaronsa.
- Scripted 48–200 tickiä realm-maailmassa:
  - tuotanto per päivä
  - joutilaat minionit
  - kassan kulku
  - hinnat
  - simulaatioaskel millisekunneissa
- Sitten malliajo realm-maailmassa (lab tai oma loop) ja health:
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
