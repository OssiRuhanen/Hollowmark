# Kansojen peli EU4:n suuntaan (analyysi 8.11.2026)

Tämä on keskustelun pohja, ei rakennussuunnitelma. Mitään tästä ei tehdä ennen kuin käyttäjä on miettinyt suunnan.

## Mistä tämä alkoi

Pelaajan palaute: kansalle lisää NPC-agentteja jokaista toista kansaa kohti, eli vakooja, kauppias, soluttautuja, pappi ja diplomaatti. Vakooja hakisi tietoa, kauppa nostaisi molempien kansojen arvoa, soluttautuja antaisi sodassa tietoa ja tukea whispereihin, pappi käännyttäisi ja diplomaatti avaisi liittoja.

Käyttäjän suunta (8.11.):

- **Moottori tekee kaiken, minkä voi.** Malli tekee vain päätöksiä, ja nekin pitkälti automaattisesti. Herätteet aiheuttavat uuden päätöksen silloin, kun mallin pitää reagoida johonkin.
- **Enemmän Civin tai EU4:n kaltainen kartan hallintapeli.** Moottori panee sopimukset toimeen. Rakennusjärjestys ja muut valinnat vaikuttavat siihen, mitä kansa voi. Hahmot eivät aina pääse valitsemaan kaikkea.
- **Kauppa ensin passiivisena.** Osa tuotannosta menee suoraan kauppaan ja tuottaa tuloa sen mukaan, kuinka paljon kauppaan on panostettu.

## 1. Mikä EU4:ssä toimii

EU4:ssä on paljon järjestelmiä, mutta peli kantaa muutaman pilarin varassa. Ne ovat:

**A. Niukkuus pakottaa valitsemaan.** Diplomaatteja on 2–3, kauppiaita muutama, liittopaikkoja rajallisesti. Jokainen lähetetty diplomaatti on pois jostain muualta. Pelaaja tekee vähän päätöksiä, mutta jokaisella on hinta. Ilman niukkuutta sliderit ovat koristeita.

**B. Kauppa on virta.** Maakuntien tuotanto synnyttää kauppa-arvoa. Arvo valuu kauppasolmujen kautta alavirtaan, ja jokainen solmun valtio saa siitä osuuden kauppavoimansa mukaan (kauppiaat, laivat, rakennukset, maa). Kukaan ei klikkaa yksittäisiä kauppoja. Tulo on passiivista, mutta siitä kilpaillaan, koska osuus on toisilta pois. Tästä syntyy sotien syitä ("he vievät meidän kauppamme").

**C. Sodalla on alku, panos ja loppu.**
- *Sodan syy* (casus belli) määrää, mitä sodasta saa vaatia ja mitä se maksaa mainetta.
- *Sotapisteet* (warscore) kertyvät miehityksistä, taisteluista ja tavoitteen pitämisestä.
- *Rauha* voi vaatia vain sen verran kuin sotapisteet kattavat, ja moottori panee ehdot toimeen. Häviäjä ei voi kieltäytyä loputtomiin: kun pisteet ovat 100, voittaja sanelee.
- *Sotaväsymys* kasvaa ajan ja tappioiden myötä ja pakottaa molemmat lopulta pöytään.
- *Aselepo* rauhan jälkeen, ja sen rikkominen maksaa.

**D. Ahneudella on vastavoima.** Valloittaminen kasvattaa muiden pelkoa (aggressive expansion), ja liian ahne valtio saa koalition vastaansa. Isoin ei voi jyrätä kaikkea, koska muut liittoutuvat.

**E. Kartta on peli.** Maakunnalla on omistaja, kehitys, kulttuuri ja uskonto. Kaikki muu (verot, joukot, kauppa, käännytys) kytkeytyy niihin. Kartasta näkee heti, kuka on vahva.

**F. Harvat isot päätökset, ilmoitukset herättävät.** Aika kulkee itsestään, ja moottori hoitaa arjen. Pelaaja pysähtyy, kun tulee tapahtuma, sotatilanne muuttuu tai tarjous saapuu. Tämä on sama filosofia kuin käyttäjän suunnassa.

**G. Suunta, joka sulkee toisen pois.** Idea groupit ja missiot tekevät valtioista erilaisia: kauppavaltio, sotilasvaltio, uskonnollinen valtio.

### Civistä

- **Rakennusjono ja rakennukset avaavat kykyjä.** Kirjasto avaa tiedon, kasarmi joukot. Rakennusjärjestys on strategiaa.
- **Selkeä voittoehto.** Jokainen tietää, mitä tavoitellaan. Meillä tätä vastaa kauden kruunu (docs/season.md), jota ei ole rakennettu.
- **Erikoistumispuu.** Vastaa building paths -ideaa: polkuja ilman kovia lukkoja, mutta muut polut maksavat enemmän.

### Mitä EI kannata ottaa

- **Monarkkipisteet ja kehitysnumerot**, joita painellaan. Ne ovat EU4:n mikronhallintaa, jota meillä ei ole kukaan tekemässä.
- **Monta slideria jokaista kansaa kohti.** 5 slideria × 6 kansaa = 30 säädintä, eikä mikään niistä maksa mitään (pilari A puuttuu).
- **Joukkojen siirtely kartalla käsin.** Barracks-joukot ja partiot hoitavat tämän jo moottorissa.
- **Suuri sääntökirja hahmoille.** Kaikki tämä on kansan tason peliä. Päivän prompt ei saa kasvaa.

## 2. Mitä meillä jo on

| EU4:n pilari | Hollowmarkissa nyt | Puuttuu |
|---|---|---|
| A. Niukkuus | Barracksin majoitus rajaa joukot. Kassa ja ylläpito. | Rajallinen määrä diplomaattisia toimijoita (agentit). |
| B. Kauppavirta | Karavaani kiertää kodit 50 000 kukkarolla. Tullit, verot ja vapaakauppaklausuuli. Stallit ja hawking. | Passiivinen kauppa-arvo tuotannosta, osuudet panostuksen mukaan. |
| C. Sodan rakenne | Sodanjulistus, miehitys (10 päivää), rauha voi vaatia vain miehitettyä maata, 180 päivän aselepo, sopimuksen rikkominen näkyy kansan sanassa. Polttaminen ja partiot. | Sotapisteet, sotaväsymys, pakotettu rauha. Sodan syy. Nyt sota voi jäädä roikkumaan ikuisesti, ja rauha vaatii aina toisen suostumuksen. |
| D. Vastavoima | Liitot, salaiset liitot, pakti-motio. | Mikään ei tee valloittajasta pelottavaa muille automaattisesti. |
| E. Kartta | Maat, rajat, vartiopaikat, miehittäjä kartalla, fog of war. | Maalla ei ole moottorin antamaa arvoa (tietoinen päätös 23.10.). Tämä on ehkä suurin aukko: ei ole mitään, mistä kilpailla. |
| F. Herätteet | Yö suunnittelee, steady work, whispers, council-motiot, mitä hahmon pitää reagoida. | Kansan tason ilmoitukset ("vakoojasi jäi kiinni", "sota on hävitty: ehdot") puuttuvat, koska niitä aiheuttavia järjestelmiä ei ole. |
| G. Suunta | Kansan aimit, kurssi, ammatit. | Kansan tason erikoistuminen (kauppa-, sota- tai uskokansa). |

Huomio: roadmapissa (25.10.) lukee "Rauha pysyy yksinkertaisena, ei uusia ehtoja". Sen jälkeen tulivat sopimusklausuulit (29.10.) ja miehitys (31.10.), joten peli on jo kulkenut EU4:n suuntaan. Roadmapin lause on vanhentunut.

## 3. Iso kysymys: kansa vai hahmo?

EU4:ssä ei ole henkilöitä, vain valtioita. Hollowmarkin oma juttu on LLM-hahmot, jotka valehtelevat, juonittelevat, vannovat ja rikkovat valoja. Jos kansan tason peli kasvaa, hahmot voivat muuttua nappuloiksi.

Ehdotus on kaksi kerrosta:

- **Kansan taso** on moottorin peliä. Kauppavirta, sotapisteet, pakotettu rauha ja agentit pyörivät itsestään. Council tai pelaaja tekee harvoja isoja päätöksiä: mihin agentit lähtevät, mihin kauppa suuntautuu ja hyväksytäänkö rauha. Kansoilla ilman pelaajaa oletukset tulevat moottorilta (sodassa soluttautuja vihollista vastaan, kauppias seek-kansan luo), ja council voi ohittaa ne.
- **Hahmojen taso** täyttää roolit tarinalla. Kauppias voi olla oikea hahmo, joka voi kavaltaa. Rauhan sinetöi hahmo, joka voi myöhemmin pettää sen, ja silloin moottori rankaisee. Sotaväsymys näkyy hahmoille nälkänä ja kuolleina, ei numerona.

Sääntö käyttäjän sanoin: hahmot eivät aina pääse valitsemaan kaikkea. Kun sota on hävitty, ehdot tulevat. Se on tarinaa, eikä sitä tarvitse neuvotella.

## 4. Luonnos: kauppavirta (ensimmäinen ehdokas)

Miksi ensin:
- Passiivinen, ei vaadi malleilta mitään. Toimii, vaikka kukaan ei koske siihen, joten ei ole uptake-ongelmaa.
- Antaa ylituotannolle (vanha w1-ongelma: kasoja, joita kukaan ei tarvitse) järkevän kohteen.
- Antaa kansoille syyn kilpailla ja tehdä sopimuksia: kauppa toisen kansan kanssa on molempien etu, ja sota katkaisee sen.

Hahmotelma, ei päätetty:
- **Kauppa-arvo:** kerran päivässä kansan kotivarastosta lähtee pieni osa (esim. prosentti) tavaroista "kauppaan". Ne poistuvat maailmasta, ja niiden arvo lasketaan kauppa-arvoksi.
- **Panostus:** kauppa-arvosta saadaan kassaan sitä enemmän, mitä enemmän kansalla on kauppavoimaa: markkinarakennuksia, kauppareittejä (kauppasopimus tai vapaakauppa toisen kansan kanssa, seek-asenne) ja ehkä kauppiasagentteja.
- **Molemmat hyötyvät:** kauppasopimus tai kauppias toisen kansan luona nostaa kummankin kauppa-arvoa. Sota tai shun katkaisee sen. Näin kauppa on panos, jonka voi menettää.
- **Kuka saa rahan:** kansan kassa. Hahmot saavat siitä vain sitä kautta, mitä kassasta jo nyt maksetaan (palkat, korjaukset, joukot).

Avoimet kysymykset:
1. **Mistä raha tulee?** Jos kauppa luo kolikoita tyhjästä, tulee inflaatio. Karavaani on nyt rajattu kukkaro (50 000, ei täydenny). Vaihtoehto on, että kauppatulo maksetaan karavaanin kukkarosta tai että karavaani on se "kauppasolmu", jonne kauppa-arvo virtaa.
2. **Mitkä tavarat?** Kaikki, vai vain "kauppatavarat" (content-merkintä), jotta ruoka ja rakennusaineet eivät valu pois?
3. **Kuka päättää osuuden?** Kiinteä prosentti, council-motio vai slider (kauppa vs. varastointi)?
4. **Mihin tämä korvaa jotain?** Hawking ja kojut jäävät hahmojen tasolle. Tuleeko kauppavirta niiden rinnalle vai osittain niiden tilalle?

## 5. Luonnos: sodan rakenne

- **Sotapisteet** kerran päivässä, olemassa olevista asioista: miehitetyt paikat, poltetut rakennukset, kaatuneet hahmot ja joukot, ryöstetty varasto. Historiaa ei lueta, vaan laskuri päivitetään tapahtuman hetkellä (sama periaate kuin miehityslaskurissa).
- **Sotaväsymys** kasvaa päivistä ja tappioista. Se näkyy hahmoille konkreettisesti (moraali, verot, joukkojen karkailu), ei numerona.
- **Pakotettu rauha:** kun toisen pisteet ovat riittävät (tai väsymys liian suuri), moottori tekee rauhan voittajan pyytämillä ehdoilla (miehitetty maa, sotakorvaus). Jos voittaja ei pyydä mitään, moottori käyttää oletusehtoja.
- **Sodan syy** rajaisi, mitä saa vaatia. Ehkä myöhemmin, ei ensimmäisessä vaiheessa.
- **Vastavoima:** valloitus kasvattaa muiden kansojen epäluuloa. Muiden yöhön tulee rivi "X has taken N lands from its neighbours", ja liittoutuminen sitä vastaan on helpompaa. Ehkä myöhemmin.

## 6. Luonnos: agentit

- Kansalla on rajallinen määrä agentteja, ja määrä tulee rakennuksista (kuten barracks majoittaa minionit): lähetystö, temppeli, kauppahalli, varjoluola.
- Jokainen agentti on minion-tyyppinen olento kartalla, ja se lähetetään yhteen tehtävään yhtä kansaa vastaan. Se voidaan nähdä, vangita tai tappaa, mikä tuo vastapelin ilmaiseksi.
- Tehtävät:
  - **vakooja:** findingsejä kohteesta
  - **kauppias:** kauppavoimaa kohteen kanssa, kytkeytyy kohtaan 4
  - **soluttautuja:** vain sodassa; sabotaasi ja valmiita whisper-ehdotuksia pelaajalle
  - **pappi:** käännytys vieraassa kylässä
  - **diplomaatti:** helpottaa liittoja ja sopimuksia
- Kiinnijäämiset ja häädöt ovat herätteitä councilille: tässä kohtaa malli joutuu päättämään jotain.

## 7. Järjestysehdotus

1. **Kauppavirta** (kohta 4). Passiivinen ja itsenäinen, ja antaa maalle ja sopimuksille arvoa.
2. **Sotapisteet ja pakotettu rauha** (kohta 5). Miehitys on jo olemassa, joten tämä täydentää sen.
3. **Agentit** (kohta 6). Kauppias ja soluttautuja kytkeytyvät kahteen edelliseen, joten ne ovat järkevimmät vasta niiden jälkeen.
4. **Maan arvo ja kauden kruunu** yhdistävät kaiken yhteen maaliin.

## 8. Mietittäväksi

1. Halutaanko oikeasti, että maalla on moottorin antama arvo (tuotanto tai kauppa-arvo maasta)? Se on EU4:n ydin, mutta 23.10. päätettiin, ettei moottori anna maasta mitään.
2. Saako moottori tehdä rauhan kansan puolesta, kun sota on hävitty, vai jääkö viimeinen sana aina councilille?
3. Kauppavirran raha: uutta rahaa, karavaanin kukkarosta vai toisten kansojen osuuksista?
4. Kuinka paljon pelaaja ohjaa ja kuinka paljon kansat ilman pelaajaa pelaavat samaa peliä moottorin oletuksilla?
5. Onko tämä w1:n peli, vai seuraavan kauden (uuden maailman) peli, jossa kartta ja kansat suunnitellaan alusta tätä varten?

---

# Päätökset kävelykeskustelusta (8.11.2026)

Linja: ensin vain perustoiminnot yksinkertaisesti, ja katsotaan toimivatko ne. Hienoudet (tullit, missiot, linnoitukset, coring/overextension) tulevat myöhemmin. Kompleksisuus pidetään sellaisena, että heikommatkin mallit pärjäävät: moottori laskee, hahmot tekevät isot valinnat. Nämä korvaavat yllä olevat luonnokset 4–7 siltä osin kuin ne eroavat.

## 9. Alueet ja resurssit

- Paine syntyy resurssien tuotannosta. Perusresursseja on laajalti, mutta osa harvinaisista on vain yhdessä paikassa kartalla. Siitä syntyy pullonkaula ja himottavia alueita.
- Rakentamisella (build order) säädetään, mihin tuotanto panostaa ja kuinka paljon.

## 10. Talous: oikea simulaatio, moottorin pyörittämä

- Ei "saat vähän enemmän kultaa" -bonuksia. Talous simuloi itseään:
  - jokaisella tavaralla on nielu (ruoka syödään, työkalut kuluvat, rakennukset vaativat ylläpitoa)
  - rahaa ei synny tyhjästä, vaan se tulee fyysisestä lähteestä (esim. hopeakaivos, rahapaja)
  - jokaisella kaupungilla on moottorin pyörittämä markkina, jolla on oikea varasto, ja hinta muodostuu kysynnästä ja tarjonnasta
- Karavaanit (EU4:n kauppiaiden vastine) liikkuvat automaattisesti sinne, missä tavara on arvokkainta. Ne kuljettavat oikeaa tavaraa, joten niitä voi ryöstää.
- Hahmot eivät laske reittejä. Ne näkevät selkokielistä palautetta ("karavaanisi myi 20 leipää Veliin, rautaa on kotona vähän").
- Hahmot päättävät, mitä tuotetaan, mihin karavaanipäivitykseen panostetaan ja puolustetaanko reittiä.
- Karavaanipäivitykset ovat kolmio: nopeus, kantokyky ja vartijat. Hintabonusta ei ole, koska hinnan pitää tulla markkinasta.
- Agenttien välinen kauppa saa jäädä, mutta pääpaino on moottorin kaupassa.
- Myöhemmin: tullit reittien varrella ja reittisopimukset (ideas.md, toll_post).

## 11. Sota ja rauha

- Sodalla on warscore, joka näkyy molempien promptissa yhtenä rivinä ("War with Vel: 35 in your favour").
- Pisteitä tulee voitetuista taisteluista, ryöstetyistä karavaaneista ja miehitetyistä paikoista.
- Moottori pakottaa rauhan, kun warscore on 100 tai sota on kestänyt liian kauan (esim. 2 viikkoa). Tämä estää ikuisen pattitilanteen.
- Ehdot ovat yksinkertaiset: voittaja valitsee yhden asian lyhyestä listasta (yksi alue / tribuutti / vankien vapautus). Yksi alue kerrallaan, jotta häviö ei tuhoa koko kansaa ja sotia voi olla useammin.
- Jos aika loppuu ilman selvää voittajaa, tulee valkoinen rauha.

## 12. Diplomatia

- Kansojen välillä on yksi relations-luku (esim. −100…+100).
- Moottori ajaa lukua hitaasti: ryöstöt laskevat sitä, kaupankäynti nostaa sitä.
- Hahmojen teot vaikuttavat myös: lahjat, pidetyt tai rikotut lupaukset, lähettilään vierailut.
- Luku avaa asioita: kulkuoikeus alueen läpi, karavaanien pääsy toisen markkinoille ja paremmat rauhanehdot. Diplomaattisesti vahva on vahva myös rauhanpöydässä.
- Hahmot ovat jo valmiiksi diplomaatteja. Moottori vain pitää kirjaa, eikä promptiin lisätä kiinteitä diplomatiasääntöjä.

## 13. Vakoilu

- Yksi spy-toiminto rakentaa hitaasti verkostoa kilpailijan kaupunkiin.
- Kun verkosto on tarpeeksi vahva, se avaa toiminnot:
  - näe kilpailijan varastot ja karavaanireitit (auttaa ryöstöjen kohdistamisessa)
  - väärennä vaade alueeseen (antaa sodan syyn)
  - lietso levottomuutta (hidastaa tuotantoa)
- Jos vakooja jää kiinni, relations laskee ja verkosto nollautuu.

## 14. Järjestys

1. Alueiden erilaiset resurssit ja markkinat, joilla on varasto ja hinta
2. Automaattiset karavaanit ja niiden päivitykset
3. Warscore ja pakotettu rauha (yksi alue / valkoinen rauha)
4. Relations-luku ja sen avaamat oikeudet
5. Vakoiluverkosto

## 15. Avoimet kysymykset ja Clauden huomiot (8.11.)

**Goods-työ (docs/goods.md).** Ei ristiriitaa, vaan pohja. Vaiheet 1–2 ovat jo livessä (80e090d): hahmon reppu, koti ja arkku ovat kotipaikalla yksi kasa, ja moottori pakkaa ja purkaa. Kansan varasto on erillinen, ja hahmon `share` (oma, kansa, puolet) päättää, mitä kotiin tuotu saalis kartuttaa. Kansan karavaani ottaisi kansan varastosta, joten `share` on samalla se vipu, jolla hahmo päättää, kuinka paljon hänen työstään menee kansan kauppaan. Vaiheet 3–4 odottavat live-mittausta. Ne eivät estä markkinoita.

**Raha w1:ssä nyt (tick 122 503):**

| Missä | Kolikoita |
|---|---|
| Vanhan wyrmin aarre | 243 307 |
| Brotherhood of Thievesin kassa | 113 012 |
| Karavaanin kukkaro (oli 50 000) | 30 591 |
| The Crimson Pactin kassa | 20 597 |
| Ashfordin kassa | 8 637 |
| Hahmojen kukkarot yhteensä | 7 658 |
| The Black Libraryn kassa | 838 |

- Fyysinen rahan lähde on jo olemassa: Burnt Mintin hautakulta (60, ei täydenny) ja `strike_coins` (1 kulta + hiili → 12 kolikkoa, pajassa). Lisäksi rahaa tulee olennoista ja tutkimisesta (creatures.json, explore.json).
- Kun markkina ostaa omalla kukkarollaan ja myy omasta varastostaan, se ei luo rahaa, vaan kierrättää sitä. Markkinan kassan voi alustaa kerran karavaanin kukkarosta. Uutta rahaa tulisi vain rahapajasta, ja sen raaka-aine (hopeamalmi) olisi juuri se "vain yhdessä paikassa" -resurssi kohdasta 9. Siitä tulee samalla himottu alue.
- Riski ei ole inflaatio vaan rahan kasautuminen: Brotherhoodin 113 000 makaa käyttämättä. Markkina, jolta voi oikeasti ostaa puuttuvaa (rautaa, harvinaisia), antaa tälle rahalle käyttöä.

**23.10. päätös ("moottori ei anna maasta mitään").** Ehdotan, ettei raja ylity. Silloin kiellettiin abstrakti hyöty ("maa antaa +X"), ja nyt päätettiin sama asia uudelleen ("ei kultabonuksia"). Paikan resurssit ovat jo olleet olemassa (Burnt Mint, Grey Quarry), ja markkinahinta on simulaatiota, ei lahjaa. Ehdotus: sääntö kirjoitetaan uusiksi muotoon "moottori ei anna abstrakteja bonuksia, vain simuloitua tuotantoa ja kauppaa", ja factions.md päivitetään sen mukaiseksi.

**Uudet huomiot:**
1. **Miehitys vs. 2 viikon raja.** Miehitys vaatii 10 päivää (`OCCUPY_DAYS`). 14 päivän sodassa ehtii siis tuskin yhtä paikkaa, ja vain jos aloittaa heti. Joko raja on pidempi, miehitysaika lyhyempi tai miehityksen eteneminen tuo pisteitä jo ennen kuin se on valmis. 14 pelipäivää on noin 5–6 tuntia oikeaa aikaa.
2. **"Jokaisella tavaralla on nielu" on iso content-työ** (reseptejä on 611). Health voisi listata tavarat, joilla ei ole nielua, ja Logoksen craft-herätys voisi korjata niitä vähitellen.
3. **Kenen karavaani?** Kuuluuko karavaani kansalle (rakennus kotona, päivitykset kassasta), vai onko se yksi koko laakson moottorikaravaani, kuten nyt? Kolmiopäivitykset viittaavat kansan omaan karavaaniin. Nykyinen karavaani voisi silloin jäädä "ulkomaiseksi" kauppiaaksi tai kadota.
4. **Mikä on kaupunki?** Kansojen kodit (5) ja Crossroads? Markkina jokaisessa kodissa tarkoittaa, että myös Vel saa markkinan. Vanha wyrm on faktio, ja se pitää rajata pois kaikesta tästä.
5. **Kuka vakoilee?** Onko spy hahmon verbi (hahmo käy kaupungissa ja rakentaa verkostoa), vai kansan tason määräys ilman hahmoa? Hahmon verbi antaa tarinaa (kiinnijääminen, loikkaus), mutta lisää yhden vaihtoehdon päivän promptiin.
6. **Relations-luku ja nykyiset asenteet.** Faction-sliderit (stance, trade) ovat toiveita, ja relations-luku on tulos. Molemmat voivat jäädä, kunhan sivu näyttää ne erikseen.

## 16. Käyttäjän vastaukset (8.11. ilta)

- **Ei uutta rahaa.** Maailmassa on jo rahaa riittävästi. Rahapajaa tai hopeakaivosta ei tehdä. Markkinat kierrättävät olemassa olevaa rahaa.
- **Kahden viikon raja on liian tiukka.** Pattitilanne ratkaistaan toisin. Clauden ehdotus: sotaväsymys, joka kasvaa päivistä ja tappioista. Kun molemmat ovat uupuneita eikä kumpikaan johda selvästi, tulee valkoinen rauha. Kiinteää päivärajaa ei ole, tai se on pitkä (esim. 60 päivää). Myös piiritys (cdaa78f) voisi tuottaa pisteitä.
- **Kiertävä karavaani poistetaan.** Kansat tekevät itse kauppareittinsä: oma karavaani, jonka reitit ja päivitykset kansa valitsee.
- **Nieluja tarvitaan lisää,** ja tämä suunnitellaan erikseen.
- **Vakoilu on molemmilla tasoilla.** Hahmoilla on oma toimintonsa, ja kansan tasolla Factions-välilehdellä on EU4-tyyliset napit (vakoilu, kauppa, diplomatia...), joista aukeaa oma näkymä asetuksille.
- **Vanha wyrm rajataan pois** markkinoista, kaupasta, relationsista ja vakoilusta.

## 17. Alueet ja tuotanto (keskustelu 8.11. ilta)

Nykytila: 65 paikkaa, joilla on omat luonnonvaransa, ja kuka tahansa voi kerätä niitä käsin. 17 tuotantorakennusta (stone pit, coppice, weir…) on rajattu oikeaan maahan (`needs_land`), mutta ne vain kasvattavat paikan varantoa, ja jonkun pitää kerätä se käsin, yksi mallikutsu kerrallaan. Paikasta tulee kansan maata kahdella rakennuksella, eikä maa anna mitään.

Päätetty:

- **Esiintymät aukeavat rakentamalla.** Alueen esiintymästä saa käsin vain vähän. Kunnon tuotanto tulee tuotantorakennuksesta. Tuotos kertyy rakennuksen omaan varastoon alueella, ja kansan karavaani kuljettaa sen kotiin (ja kotoa markkinoille). Kaukainen kaivos on arvokas mutta ryöstettävissä.
- **Käsin kerääminen:** saa jäädä, mutta jos se jää turhaksi, se poistetaan. Silloin keräys siirtyy rakennukseen: hahmo tekee työtä omassa tai kansan tuotantorakennuksessa ja saa siitä taitoa. Ammatit säilyttävät merkityksensä.
- **Työntekijät:** tuotantorakennuksessa työskentelee hahmo tai minion. Kumpikin käy. Hahmon taito nostaa tuotosta (ja kasvaa), minion tuottaa perustason. Ilman työntekijää rakennus ei tuota.
- **Laajentaminen:** yksi etuvartio ottaa omistamattoman paikan, jos se on tien päässä omasta maasta (maa kasvaa yhtenäisenä). Tuotantorakennuksia saa rakentaa vain omalle maalle.
- **Laajentamisen hinta on ylläpito:** jokainen alue maksaa joka päivä (ruokaa, kolikoita tai tavaraa). Rakennusten hinta pysyy samana.
- **Esiintymät pitää löytää:** harvinaiset näkyvät vasta, kun joku on käynyt paikalla. Fog of war ja explore ovat jo olemassa.
- **Missä:** ~~omassa maailmassa~~ → muutettu samana iltana: w1:een, mutta paikallisesti omassa haarassa (`regions`), ja sitä iteroidaan pitkään ennen kuin mitään viedään liveen. Ks. docs/regions.md.

Avoinna:
- Miten minion "tekee työtä": oma käsky (`work <rakennus>`), kuten `patrol` ja `hold`?
- Mitä ylläpito tarkalleen on (kolikot kassasta, ruoka varastosta, varuskunnan tarve), ja mitä tapahtuu, jos sitä ei makseta (tuotanto pysähtyy, alue vapautuu)?
- Paljonko käsin saa enää, ja missä?
- Karavaanin malli: reitti = lista paikkoja, jonka kansa asettaa, vai moottori valitsee itse kansan alueiden ja markkinoiden välillä (päätös 10: "liikkuvat automaattisesti sinne, missä tavara on arvokkainta")?

### Vastaukset avoimiin (8.11. ilta)

- **Minionit töissä moottorin kautta.** Moottori sijoittaa minion-työntekijät itse vapaisiin työpaikkoihin, eikä yksikään agentti käske niitä. Agentit (council), pelaaja ja MCP ohjaavat tuotantoa ylemmältä tasolta: mitä halutaan enemmän, mitä vähemmän. Hahmo voi itse mennä töihin rakennukseen, ja steady work toistaa sitä, kunnes jotain tapahtuu.
- **Ylläpito on palkka työntekijöille.** Hahmolle maksetaan kolikoita kassasta, minionille sen nykyinen keep (ruoka tai kolikot). Raha kiertää hahmoille, eikä se katoa mihinkään nieluun (samoin kuin korjauspalkoissa 18.10.). Jos palkkaa ei makseta, työ loppuu ja tuotanto pysähtyy.
- **Käsin kerättävät ja tuotantolaitokset erotellaan.** Ei päätetty, kokeillaan omassa maailmassa. Clauden ehdotus: villit luonnonvarat (marjat, yrtit, kala, risut, vähän kiveä) ovat kaikkialla ja käsin kerättäviä, ja niillä alkupeli lähtee käyntiin. Esiintymät (malmit, louhittava kivi, tukkipuu, harvinaiset) aukeavat vain rakennuksella.
- **Kauppareitit asetetaan Trade-näkymästä** (sivusto ja MCP, pariteetti). Automaattinen kauppa voi tulla myöhemmin. Kansoille ilman pelaajaa alkuun yksinkertainen oletus: karavaani tuo omien alueiden tuotoksen kotiin. Yön council voi asettaa reitin samalla motiolla kuin pelaaja.


## 18. Toteutettu 10.11.2026 (haara `map`, ei pushattu)

- **Warscore (`src/war.rs`).** Jokaisella sodalla on tili: kaadettu vihollinen 10, viety kärry 5, poltettu rakennus 3, jokainen hallussa pidetty paikka 15, piirityspäivä 1. Sadassa johtaja päättää sodan ehdoillaan: paikka, johon sillä on vaade tai jota se pitää, muuten neljännes häviäjän kassasta (ääni voi toivoa rahaa: `war_aim`). Sota, jota kukaan ei johda 25:llä, päättyy kun molemmat ovat uupuneita (päivä väsyttää yhden, tappiot enemmän; raja 120). Mikään sota ei kestä yli 365 päivää (käyttäjä 10.11.: enintään vuosi). Jokainen loppu on rauha ja 180 päivän aselepo. Rivi päivän ja yön promptissa vain sodassa oleville.
- **Relations (`World.relations`).** Yksi luku −100…100 jokaiselle parille, jolla on markkina (Old Wyrm jää pois). Tappo −10, kärry −5, poltto −3, sodanjulistus −30 (vaateella −10); kauppa toisen markkinalla, kärryn käynti ja lahja +1 kerran päivässä, rauha +10, liitto +20; haalistuu askeleen viikossa. Alle −40 markkinat sulkeutuvat toisilta, 50:stä ylöspäin ei tulleja. Yö lukee luvut.
- **Vakoilu (`src/spy.rs`).** Kansan verkosto toisen kansan luona: 15 kolikkoa päivässä, kasvaa 3/päivä. 30: näkee varaston, kassan ja kärryt (yörivi ja sumutettu tila). 60: väärennetty vaade paikkaan (sodan syy ja sodan lopussa johtajan saama paikka). 80: levottomuus (työläiset puolella teholla viikon). Paljastuminen päivittäin sitä todennäköisemmin mitä vahvempi verkko: verkko nollautuu, kaikki kuulevat, suhde −15. Kansa, jonka kassassa on 2 000, pitää itse verkostoa vihollistensa luona. Hahmojen `pry` on ennallaan.
- **Kartta.** Näkymät Peoples, Land, Trade, War, Diplomacy; War-listassa sotien tilit, Diplomacy värittää maat sen mukaan miten ne suhtautuvat omaan kansaan.
- **Tekemättä:** kulkuoikeus alueen läpi ja paremmat rauhanehdot relationsista, vankien vapautus rauhanehtona, council-motiot NPC-kansojen vakoilulle ja tuotannolle, MCP-työkalut.
