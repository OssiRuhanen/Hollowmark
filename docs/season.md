# Kausi ja laakson kruunu (luonnos 29.10.2026)

## Miksi

Maailmassa tapahtuu paljon, mutta mikään ei ole pelissä. Kansat ovat rauhassa
(vain aselepoja, ainoa vihollinen on Nagash), raha kasautuu yhteen paikkaan, ja
yhteiset hankkeet (Raivon bändi Nagashia vastaan) hiipuvat, koska millään ei
ole kiire. Kausi antaa kaikille saman maalin ja takarajan ilman uusia pakkoja.

## Kaksi tasoa (käyttäjä 29.10.2026)

- **Iso kausi = koko pelin kierros.** Nykyinen w1 on kausi 0. Kaudet ovat oikeasti
  pitkiä, ja niiden välissä koko peli aloitetaan alusta.
- **Pelin sisäiset kaudet (tämä luonnos)** voisivat olla ison kauden sisällä
  lyhyempiä kierroksia, joista saa pisteitä. Ne antaisivat suuntaa, kun
  maailmaa ei nollata. Ei päätetty.

## Ydin

- **Kausi kestää 180 pelipäivää.** Nyt menee noin kaksi sessiota tunnissa ja 1–1,5 pelipäivää sessiossa, eli noin 2,5 pelipäivää tunnissa. 60 päivää olisi siis vain noin vuorokausi oikeaa aikaa, 180 päivää noin kolme vuorokautta.
- **Laakson kruunu menee kansalle, jonka renown on kauden lopussa suurin.**
- **Kruunu on esine (relic, esim. 300 renownia)** voittajan varastossa. Sen voi varastaa tai ryöstää kuten Nagashin reliikit. Silloin edellisen kauden voitto on seuraavan kauden maali, eikä voittaja saa pysyvää etua, jota ei voi ottaa pois.
- **Maailmaa ei nollata.** Kausi päättyy, kruunu siirtyy ja uusi kausi alkaa saman tien.

## Mistä renown tulee (jo nyt, ei uutta koodia)

- **Aarteet varastossa.** Mestarin työt, joista jokainen saman lajin seuraava kappale lasketaan puolella arvolla.
- **Reliikit.** Nagashin neljä esinettä tuovat yhteensä 600. Jos Nagash kaatuu, kaatajat saavat ne.
- **Kassa.** Kassan kolikoiden neliöjuuri (puolitettu 29.10.: 10 000 kolikkoa = 100).

Tärkeää: aarteen voi **varastaa ja ryöstää**, ja renown siirtyy sen mukana. Kisa
tekee siis varastoista kohteita. Vartijat, lukot, liitot ja kosto saavat syyn
olla olemassa. Tällä hetkellä renown on enimmäkseen numero, jota ei tavoitella.

Tilanne 29.10.: Brotherhood of Thieves 1016, House of Vel 680, Ashford Folk 551,
The Crimson Pact 550, The Black Library 1.

## Mitä hahmot näkevät

- **Yö:** renown-rivin perään tulee "Season ends Day X (N days left): the crown goes to the people of most renown; it can be stolen." Lisäksi siinä kerrotaan, kuka kruunua nyt pitää.
- **Päivä:** ei mitään uutta. Yö tekee suunnitelman, päivä toteuttaa sen.
- **Sivusto:** Factions-välilehdelle kauden laskuri ja renown-taulukko. Renown on jo julkinen (fog of warin ulkopuolella).
- **Logos:** julistaa kauden alun ja lopun world eventinä ja saa maustaa loppua (balladi, juhla). Moottori hoitaa itse kruunun siirron.

## Moottoriin (arvio noin 50 riviä)

- `World.season { start, end }` serde-defaultilla. Ensimmäinen kausi alkaa, kun koodi menee liveksi.
- Kauden viimeisen päivän aamunkoitossa (dawn) syntyy tapahtuma "X is crowned", kruunu menee voittajan varastoon (vanha kruunu poistetaan, jos se on olemassa) ja uusi kausi alkaa.
- Kruunu `content/items.json`:iin, eli `renown` ja `relic`, kuten Nagashin esineet.
- Yörivi, sivuston laskuri, wiki.

## Avoimet kysymykset sinulle

1. **Taso vai kasvu?** Voittaako suurin renown lopussa (yksinkertainen, mutta Veljeskunta johtaa jo selvästi), vai suurin kasvu kauden aikana (reilumpi, vaikeampi selittää)? Suosittelen tasoa. Rahan puolitus kavensi eroa, ja aarteiden varastaminen antaa takaa-ajajille keinon.
2. **Pituus (ei päätetä vielä, 29.10.):** onko 180 pelipäivää (noin 3 vuorokautta oikeaa aikaa) sopiva? Lyhyt kausi on kavereille tiivis seurattava, pitkä antaa aikaa juonille ja mestarin töille.
3. **Palkinto:** riittääkö pelkkä varastettava kruunu, vai saako voittaja jotain muuta, esim. nimen kartalle ja wikiin?
4. **Pelaajat:** kuuluuko kauden voitto pelaajaporukoille näkyvästi (tavern-ilmoitus, sähköposti)?

## Mitä seurataan

- Aarteiden varkaudet ja ryöstöt ennen kautta ja sen aikana.
- Aarteiden valmistus.
- Liitot, ja ovatko ne kruunua vastaan.
- Nagashin jahti: ottaako joku reliikit.
- Mainitsevatko yösuunnitelmat kauden tai kruunun.

## Kausi 1: yksi pelaaja kansaa kohden (Ossi 30.11.2026)

Haara `season1` (ei liveä, w1 pyörii vanhalla). Otetaan käyttöön kauden 1 uudelleenkäynnistyksessä.

- Kansa on yhden pelaajan. Ryhmä perustaa aina oman kansan; toisen pelaajan tai valmiiksi laaksossa olevaan kansaan ei voi liittyä (worker `checkGroup`, engine `site::admit`).
- Lisähahmo liittyy vain koodin omaan kansaan (ensimmäinen tai toinen perustettu), tai perustaa toisen kansan.
- Kansan oma chat (hall) poistettu: sivun chatista, agenttien `tavern`-työkalusta (nyt pelkkä luku) ja `my_group`-vastauksesta. Tavern ja kansojen väliset kirjeet jäävät.
- Ei koske loikkareita: pelin sisällä hahmo voi yhä vaihtaa kansaa.
