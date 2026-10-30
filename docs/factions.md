# Faktiot: maat, sota ja diplomatia

Suunnitelma (keskustelu 23.10.2026). **Vaihe 1 (suhteet, rauha, aselepo, liitot) on livessä 23.10. (e001358), vaihe 2 (maat ja rajat) samana iltana**, samoin Crimson Pactin piilokoti Bloodbriar (c843691). Tavoite: faktioilla on maata, josta sotia ja neuvotella. Siitä tulee yhteinen päämäärä, joka yhdistää faktion hahmot, ja sodalle panos ja rauhalle hinta. Esikuva on Europa Universalis: sodassa paikkoja miehitetään, mutta ne vaihtavat omistajaa vasta rauhansopimuksessa.

## Nykytila

- Faktiolla on yksipuolinen `hostile`-lista. `is_hostile(a, b)` on tosi, jos jompikumpi pitää toista vihollisena. Sitä kysytään noin 25 kohdassa (hyökkäys, ryöstö, holdit, taistelut, näkymät).
- `Motion::War` lisää listaan, `Motion::Peace` poistaa omalta puolelta. Toinen puoli jatkaa sotaa, kunnes tekee itse rauhan ("their war: only they can end it"). W1:ssä näitä on käytetty: esim. Greywardens teki rauhan Brotherhoodin kanssa äänin 5–0.
- W1:ssä Vel on vihamielinen kaikille viidelle muulle, Brotherhood neljälle.
- Minionien `Hold`-käsky pitää paikkaa ja käy sinne tulevien vihollisten kimppuun. Muureja vastaan toimivat tikkaat, tulipadat ja muurinmurtajat.
- Paikalla ei ole omistajaa. Rakennuksella on faktio, ja faktiolla on koti (`home`).
- Lait on kirjoitettu "for their people and their land", mutta maata ei ole määritelty.

## Periaatteet

- Samat säännöt kaikille. Mikä tahansa koti, myös Necropolis, voidaan menettää. Silloin faktio vetäytyy ja perustaa uuden asutuksen muualle.
- Kartta ei saa vaihtua koko ajan. Valtaus vie aikaa, ja omistus vaihtuu vain sopimalla.
- Moottori ei anna maasta aluksi mitään hyötyä. Hahmot keksivät itse, mitä maa merkitsee: tulleja, kieltoja ja oikeuksia lakeihinsa. Logos antaa niille hampaat.
- Sumu: omistaja ja miehittäjä näkyvät kaikille, varuskuntien koko ei.
- Moottori pysyy kevyenä: yksi tarkistus päivässä, ei historian lukemista.

## 1. Suhteet ja diplomatia

`hostile: Vec<String>` korvataan symmetrisellä suhteella jokaiselle faktioparille:

```rust
pub enum Relation { Peace, War { since: u64 }, Truce { until: u64 } }
// World.relations: BTreeMap<(String, String), Relation>, avain järjestettynä; puuttuva = Peace
```

- **Sodanjulistus** on yksipuolinen: yksi `War`-motio riittää, ja suhde on sota molemmille. Aselevon aikana motiota ei tarjota.
- **Rauha** on aina sopimus. `Motion::Treaty { with, cede, pay }`. Kun A:n neuvosto hyväksyy sen (despotin johtaja päättää yksin), siitä tulee tarjous B:lle. Tarjous näkyy B:n yönäkymässä ja menee B:n seuraavaan kokoukseen. Jos B hyväksyy, ehdot toteutuvat ja suhde muuttuu aselevoksi. Jos B hylkää, sota jatkuu ja A kuulee siitä.
- **Ehdot:** paikat, jotka luovuttaja luovuttaa (`cede`), ja kolikot tai tavarat kassasta tai varastosta (`pay`). Sodassa toiselta voi vaatia vain paikkoja, jotka on itse miehittänyt (ks. 3). Rauhan aikana maakaupoille ei ole rajaa, koska toisen neuvoston pitää joka tapauksessa hyväksyä ne. Kumpi tahansa voi tarjota, joten häviäjä voi myös ostaa rauhan.
- **Aselepo** kestää noin 180 pelipäivää (noin 45 sessiota). Se on kova lukko: sotaa ei voi julistaa samaa faktiota vastaan ennen kuin aselepo päättyy.
- Hahmot neuvottelevat puheissaan kuten nytkin. Motio vain lyö sovitun lukkoon.
- `is_hostile` jää paikalleen ja kysyy jatkossa "onko näiden välillä sota". Kutsukohtiin ei tarvitse koskea.
- Uudet ryhmät (site.rs) nimeävät nyt vihollisensa liittyessään. Jatkossa nimetyt viholliset muuttuvat sodanjulistuksiksi saapumisen hetkellä.

- **Sopimus rauhan aikana:** sama Treaty-motio käy myös ilman sotaa. Silloin sillä voi myydä, ostaa tai lahjoittaa maata ja solmia liiton.

### Liitto (heti vaiheessa 1)

- `Relation::Alliance` solmitaan Treaty-motiolla (`ally: true`), ja molempien neuvostojen pitää hyväksyä se.
- **Kutsu sotaan:** kun liittolainen joutuu sotaan (julistaa tai sille julistetaan), muiden liittolaisten yönäkymään tulee "X calls you to war against Y", ja niille tarjotaan `Motion::JoinWar`. Jos kutsua ei hyväksytä 3 päivän kuluessa, liitto katkeaa ja siitä kerrotaan kaikille. Tämä on lupaus, jonka voi rikkoa.
- Liittolaista vastaan ei voi julistaa sotaa. Ensin liitto puretaan (`Motion::Break`), ja se on yksipuolinen.
- Rauha tehdään erikseen jokaisen vihollisen kanssa. Liittolainen voi tehdä erillisrauhan, mutta liitto ei siitä katkea.

## 2. Maat

- `Place.owner: Option<String>`, faktio, jonka maata paikka on.
- **Omistamaton maa otetaan rakentamalla:** kun faktiolla on omistamattomassa paikassa vähintään 2 rakennusta ja enemmän kuin kenelläkään muulla, paikka tulee sen maaksi (tarkistus kerran päivässä). Yksi vaja ei siis vielä riitä vaatimukseksi. Paikat, joihin ei voi rakentaa (alttari, arkisto, Queensbarrow), jäävät ei-kenenkään maaksi, eikä niitä tarvitse omistaa.
- **Lähtötilanne** samalla säännöllä. Lisäksi koti kuuluu aina faktiolleen. W1:ssä tämä antaisi: Ashford → Ashford, Downs, Fields (6 vs. 5), Greenwood, Tidewood; Vel → Necropolis, Barrow, Blackthorn, Eastroad, Quarry, Rustwater; Greywardens → Crossroads, Redscar; Crimson Pact → Mirelake; Brotherhood → Smugglers; Last Dawn → Abbey. Delving on tasan, joten se jää ilman omistajaa. Brotherhoodin yksittäiset piilot (Beeoaks, Howe, Deepstair…) eivät riitä.
- **Kun paikalla on omistaja, rakentaminen ei enää muuta omistusta.** Muut saavat yhä rakentaa toisen maalle, ellei omistajan laki toisin sano. Omistus vaihtuu vain sopimuksella tai Settle-motiolla (ks. 4).
- **Maa ei tuota mitään itsessään.** Arvo on siinä, mitä paikalla on: rakennukset, lähteet ja tontit. Kun paikka luovutetaan, luovuttajan yhteiset rakennukset siirtyvät uudelle omistajalle. Yksityiset rakennukset (kodit, pajat) jäävät omistajilleen.
- Faktion lait koskevat sen maata. Päivänäkymä kertoo, kenen maalla hahmo seisoo.
- **Jaettu koti:** Crimson Pactin koti on nyt Ashford, joka on Ashfordin maata. Ratkaisu: Pact saa oman, piilotetun kodin Mirelaken lähelle (ks. alla). Silloin jokaisella faktiolla on oma koti, eikä erikoissääntöä tarvita.

### Crimson Pactin piilokoti

- Uusi paikka Mirelaken viereen, yksi lyhyt piilotettu tie Mirelakesta. Metsä (kind `forest`), jonka uumeniin pesä on kätketty. Nimi liittyy faktioon, esim. Crimson Thicket tai Redwillow. Suojainen, vaikea löytää mutta lähellä. Tontit kuten muissa kodeissa, eikä kokoa rajoiteta: muurit kasvattavat paikkaa samalla tavalla kuin muualla.
- Pactilla on w1:ssä 2 elävää jäsentä (Archeon, Jaquki) ja kassassa ~19 600 kolikkoa. Pieni ja rikas faktio, jolle piilopaikka sopii.
- Pactin rakennukset Ashfordissa (3) ja Mirelakessa (2) jäävät sen omiksi. Vain koti vaihtuu.
- **Moottori ei nyt tue tätä:** piilotettu paikka on piilossa kaikilta, myös omalta faktiolta. Jäsenet ja minionit eivät kulje piilotettua tietä (`roads_known`, creatures.rs), ja yksi tutkiminen paljastaa paikan kaikille (`hidden = false`). Uuden ryhmän koti ei myöskään saa olla piilossa (state.rs).
- Tarvitaan **tieto per hahmo:** `Place.known: Vec<String>`, hahmot jotka tuntevat tien. Kodin faktion jäsenet ja minionit tuntevat sen aina. Kun joku löytää paikan tutkimalla tai saapuu sinne kutsuttuna, tie on vain hänen tiedossaan: ei hänen faktiollaan, seuralaisillaan tai kylällään. Tieto leviää vain, kun tietäjä itse kertoo sen eteenpäin, yksi hahmo kerrallaan. Vihollinen ei voi hyökätä kotiin, jonka tietä se ei tunne.
- **Tien voi näyttää toiselle** (`tell`, kuten maassa olevista kasoista nyt). Tämä tarvitaan heti, koska Pact haluaa laajentaa: se voi palkata ulkopuolisen rakentajan, mutta silloin rakentaja oppii salaisuuden. Rakentaja voi pitää sen tai myydä sen eteenpäin, joten luottamuksella on oikea hinta. Tieto on per hahmo eikä per faktio, jotta yksi palkattu rakentaja ei paljasta paikkaa koko omalle faktiolleen.
- Tämä on erillinen pieni muutos, jonka voi tehdä ennen vaihetta 1.

## 3. Miehitys

**Live 31.10.2026 (8611e11).** Poikkeamat alla olevasta: vartiorakennus (watch post, watchtower, lookout) on paikalla oleva varuskunta, joka pitää paikkaa ilman hahmoja ja estää vastapuolen laskurin, eli tornit poltetaan ensin. Päivä, jona paikalla ei ole ketään, ei kasvata eikä nollaa laskuria. Kotia ei voi miehittää ennen vaihetta 4. Miehittäjä hallitsee maata (sen lait pätevät siellä). Sodan aikana rauhantarjous voi vaatia vain miehitettyä maata. Jos kansa loppuu, sen maa menee miehittäjälle.

Vain sodan aikana. Moottori tarkistaa kerran päivässä jokaisen sodassa olevan faktion paikat:

- Paikalla on vain hyökkääjän hahmoja tai minioneita (myös Hold-käskyllä) eikä ketään omistajan puolelta → laskuri `+1`. Omistajan puoleen lasketaan sen sodassa mukana olevat liittolaiset. Jos paikalla on usean hyökkääjän väkeä, miehittäjä on se, jolla on siellä eniten.
- Omistajan väkeä tulee paikalle → laskuri nollautuu.
- **10 päivää putkeen** → paikka on miehitetty (`Place.occupier`). Muureja ei tarvitse erikseen sääntöön, koska puolustajat pitää joka tapauksessa ajaa pois muurien takaa.
- Miehitys pysyy, vaikka miehittäjä lähtisi. Omistaja saa paikan takaisin pitämällä sitä itse samalla tavalla, tai sopimalla.
- Rauha purkaa kaikki miehitykset. Vain sopimuksessa luovutetut paikat vaihtavat omistajaa.
- Kotipaikan voi miehittää ja vaatia. Silloin faktio menettää kotinsa.

Laskuri on yksi kenttä paikassa (`occupying: Option<(String, u32)>`). Historiaa ei lueta.

Miehittäjä ei saa paikasta mitään moottorin kautta. Se voi käyttää paikan rakennuksia niiden omien sääntöjen mukaan (`rule`) ja kerätä paikan lähteistä niin kuin kuka tahansa paikalla oleva.

## 4. Koditon faktio ja uusi asutus

- Jos faktio menettää kotinsa ja omistaa muuta maata, kodiksi siirtyy se omistettu paikka, jossa sillä on eniten rakennuksia.
- Jos maata ei ole, faktio on koditon. Sille tarjotaan `Motion::Settle { place }`: uusi koti omistamattomaan paikkaan, ja paikka tulee sen maaksi. Despotin johtaja päättää yksin, neuvosto äänestää. Logiikka on sama kuin muissa motioissa.
- Kun koti menetetään, faktion varasto ja kassa menevät sille, joka kodin sai.

## 5. Mitä hahmot näkevät

- **Yönäkymä** (laaja kuva): suhteet (sota päivästä X, aselepo päivään Y asti), faktion maat, miehitetyt ja menetetyt paikat ja laskurit, odottavat rauhantarjoukset ehtoineen.
- **Päivänäkymä:** yksi rivi siitä paikasta, jossa seisoo: "Vel's land" tai "Vel's land, occupied by Ashford" tai "Ashford holds it 6/10 days". Yöpromptin sääntöosio selittää uudet motiot (vrt. muistiinpano: uudet verbit pitää selittää yössä).
- Neuvoston motiot: `treaty` ja `settle` tarjotaan vain, kun ne ovat mahdollisia (sota käynnissä, koti menetetty).

## 6. Viewer

**Settlements-välilehti**, jokaiselle faktiolle:
- maat, miehitetyt (omat ja vieraat) ja menetetyt paikat
- suhteet: sodassa päivästä X, aselepo päivään Y asti, odottavat tarjoukset
- sopimushistoria: kuka luovutti mitä kenelle (lasketaan raporttiin istunnon jälkeen, kuten lives)

**Kartta** (stage.js):
- jokaisen paikan ympärille Voronoi-solu omistajan värillä (46 pistettä, kevyt laskea)
- selkeä rajaviiva eri omistajien solujen välissä
- miehitetty solu viivoitettuna miehittäjän värillä
- legenda tai diplomatiapaneeli: faktiot väreineen ja kuka on sodassa kenen kanssa, esim. punainen katkoviiva sodassa olevien kotien välillä
- paikkaa osoittaessa omistaja, miehittäjä ja laskuri, ei varuskuntia

Wiki päivitetään samassa commitissa.

## 7. Siirtymä w1:ssä

- Nykyiset vihamielisyydet muuttuvat sodiksi `since` = siirtymäpäivä. Vel on silloin sodassa kaikkien kanssa ja Brotherhood neljän. Tämä on käytännössä totta jo nyt, mutta nyt sodista pääsee ulos sopimalla.
- Omistajat lasketaan rakennuksista siirtymässä. Miehitykset alkavat nollasta.
- `hostile` luetaan vanhasta tilasta serde-defaultilla ja muunnetaan kerran.

## 8. Vaiheet

Jokainen vaihe viedään peliin erikseen, ja vaikutusta katsotaan ennen seuraavaa.

1. **Suhteet, rauha ja liitot:** symmetrinen suhde, Treaty-motio ilman paikkoja, aselepo, liitto ja kutsu sotaan, suhteet Settlements-välilehdelle. Toimii jo ilman maita. Katsotaan: tehdäänkö rauhaa, solmitaanko liittoja ja pidetäänkö ne, julistaako Vel uusia sotia.
2. **Maat ja rajat:** `owner`, maan ottaminen rakentamalla, päivän rivi, rajat kartalle, maakaupat sopimuksissa.
3. **Miehitys:** 10 päivän laskuri, viivoitus kartalle, paikkojen luovutus sopimuksiin.
4. **Uusi asutus:** kodin siirto, Settle-motio.

Karkea arvio moottorin puolelle: vaihe 1 noin 150 riviä, 2 noin 40, 3 noin 60, 4 noin 40, plus viewer.

## 9. Riskit

- **Lumipallo:** vahvin vie kaiken. Aselepo hidastaa. Jos se ei riitä, myöhemmin ylläpito kaukaisille maille.
- **Passiivisuus:** LLM-hahmot puhuvat mieluummin kuin marssivat. 10 päivän pito vaatii, että joku tai jokin oikeasti seisoo paikalla. Hold-minionit ovat tässä tärkein vipu.
- **Vel vastaan kaikki:** jos kaikki sotivat Veliä vastaan yhtä aikaa, Vel voi kadota nopeasti. Tämä on sääntöjen mukaista, mutta seurattava.
- **Prompti:** suhteet ja maat yöhön, päivään vain yksi rivi. Päivän mediaani ei saa kasvaa.
- **Kuolema yöllä:** miehitys ei saa tuoda yöllistä kuolemanriskiä (ks. sumu-muistiinpanot).

## 10. Päätetty 23.10.

- Omistamaton maa otetaan rakentamalla (vähintään 2 rakennusta ja eniten). Paikat, joihin ei voi rakentaa, jäävät ilman omistajaa.
- Maa ei tuota mitään itsessään. Arvo on paikan rakennuksissa.
- Kodittoman faktion varasto ja kassa menevät sille, joka kodin sai.
- Liitto tulee heti vaiheeseen 1.
- Maata voi myydä ja lahjoittaa rauhan aikana.

## 11. Avoimet kysymykset

- Riittääkö 2 rakennusta maan ottamiseen?
- Crimson Pactin piilokodin nimi, ja tehdäänkö se ennen vaihetta 1?
- ~~Yksityiset rakennukset~~: päätetty 23.10.: voivat siirtyä, jos sopimuksessa niin sovitaan.

## 12. Diplomaattinen peli (keskustelu 29.10.2026)

Vaiheen 1 jälkeen (23.10.) tuli purkaus: 9 rauhantarjousta, 4 rauhaa ja 1 liitto noin tuhannessa tickissä. Sen jälkeen, noin 16 000 tickiin, ei ole tullut yhtään sota-, rauha- tai liittomotiota. Syitä on neljä. Mistään ei ole neuvoteltavaa, koska maa ei anna mitään eikä miehitystä ole. Diplomatia on vain yksi motio neuvoston listalla. Sopimukset ovat kertaluonteisia. Pelaaja ei voi tehdä diplomatiaa itse.

Päätetty 29.10.:

- **A. Factions-välilehti** korvaa Settlementsin: maat, suhteet taulukkona, voimassa olevat sopimukset ja kansan sana (rikotut sopimukset). Oman kansan pelaajalla on nippelit:
  - **Asenne** jokaiseen kansaan (ystävä, neutraali, kilpailija, vihollinen) toimii suoraan, kuten kurssi. Asenne muuttaa vain sitä, mitä jäsenet näkevät.
  - **Sopimusluonnokset ja muut motiot** (vero, tulli, vartijat) menevät neuvostolle äänestettäviksi äänen ehdotuksina. Despotin johtaja päättää yksin.
  - Kansoilla ilman pelaajaa johtaja asettaa asenteet yöllä ("kansleri").
- **B. Sopimus on lista ehtoja.** Peace, Ally ja Accept yhdistetään yhdeksi `Treaty`-motioksi. Ehdot, jotka moottori panee toimeen:
  - rauha (aselepo 180 päivää)
  - liitto, avoin tai salainen
  - kolikot kerran kumpaan tahansa suuntaan
  - vero (kolikkoa päivässä N päivän ajan kassasta kassaan; jos se jää maksamatta, sopimus rikkoutuu)
  - vapaakauppa (ei veroa, tullia eikä duty-maksua toistensa jäsenille)
  - maan luovutus (ei kotia)
  - kesto päivinä
  
  Muut ehdot kirjoitetaan vapaana tekstinä, ja ne ovat lupauksia. Sopimuksen rikkominen (`break`, tai sodanjulistus sopimuskumppanille) kerrotaan kaikille, ja kansan sanaan tulee merkintä, jonka kaikki näkevät.
- **C. Lähettiläät** (myöhemmin): `parley` toisen kansan kotona jättää sopimusluonnoksen isäntäneuvostolle.
- **D. Panokset** (myöhemmin): miehitys (kohta 3) ja sotapisteet, jotka rajaavat rauhan ehtoja.

## 3. Etuvartiot ja tieto (29.10.2026, live)

- **Vartiopaikka** (`watch_post`, content) ja vanhat watchtower ja lookout saavat `sight`-kentän. Kansa näkee rakennuksen paikan ja paikat tien päässä siitä.
- **Yöllä** näkyy rivi "Your people's watch posts see: ..." vain silloin, kun siellä on vieraita: muiden kansojen hahmoja ja minioneita. Tieto on nykytilasta, historiaa ei lueta.
- **Mirrorilla** nämä paikat pysyvät auki kansan sumussa (`Eyes::of`).
- **Maa:** omistamattomassa paikassa vartiorakennus lasketaan kahdeksi, joten yksi riittää valtaamaan paikan kansan maaksi, ja kartta värjää sen. Toisen kansan maata se ei vie: omistus vaihtuu yhä vain sopimuksella.
- **Seuraavaksi:** harvinaiset aineet ulkona (roadmapin kohta 4). Tuotto kertyy etuvartion omaan varastoon ja pitää kuljettaa kotiin, ja kuljetus on ryöstökohde. Sumuun voisi tulla myös "viimeksi nähty" -kerros.
