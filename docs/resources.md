# Resurssien inventaario: mitä on, mistä se tulee ja mihin sitä tarvitaan

Kävelykeskustelu 30.11.2026. Ossi: "Maaläntien pitäisi olla arvokkaita. Nyt on aika sama, missä sun maaläntti on" (vrt. Civ, jossa asuinpaikan valinta on puoli peliä). Hevoset ovat hevosia ja rauta on rautaa, ja alueelle voi rakentaa kaivoksen, kuten nytkin. Harvinaisten resurssien pitäisi olla sellaisia, joita pelaajat haluavat tavoitella.

Lähde: `content/world.json` (73 paikkaa, uuden maailman pohja; w1:n kartta on voinut kasvaa tästä), `buildings.json`, `recipes.json`, `items.json` ja `creatures.json`. Laskentaskripti löytyy tämän dokumentin lopusta.

## 1. Perusresurssit (paikkojen lähteet)

| resurssi | paikkoja | regen/pv yhteensä | käyttö resepteissä | käyttö rakennusten hinnassa (rak., määrä) | huomio |
|---|---|---|---|---|---|
| water | 41 | 460 | 43 | 0 | kaikkialla, ei merkitystä sijainnille |
| stone | 21 | 111 | 16 | **109 (22 690)** | koko rakentamisen selkäranka |
| plank | 5 (+ sahaus puusta) | 52 | 66 | **115 (16 744)** | koko rakentamisen selkäranka |
| bones | 14 | 16,5 | 49 | 14 (1 920) | undeadien tarve |
| grave_gold | 12 | 4,5 | 27 | 3 (62) | |
| fish | 9 | 67 | 12 | 2 (1 400) | |
| wheat | 8 | 30 | 18 | 1 (250) | |
| herbs | 8 | 29 | 11 | 0 | |
| wood | 7 | 60 | 35 | 19 (1 500) | |
| iron_ore | 7 | 24 | 5 | 4 (580) | ainoa oikea "strateginen" perusaine |
| berries | 5 | 29 | 0 | 0 | vain syötävää |
| oak_bole | 5 | 2,5 | 7 | 2 | |
| iron_ingot (valmiina) | 4 | 4 | 41 | 16 (499) | hylyt ja leirit |
| raw_meat | 4 | 11 | 8 | 0 | + metsästys |
| clay | 1 | 24 | 6 | 3 (242) | Mirelake |
| charcoal | 1 | 6 | 37 | 3 (526) | Smoulder-Moss + kiln |
| galena | 2 | 8 | 1 | 0 | lyijy: yksi resepti |
| salt | 2 | 18 | 15 | 0 | |
| flax | 2 | 22 | 9 | 1 | |
| spice, silk, spirit | 1–2 | 1–3 | 3–14 | 0–1 | Smugglers' Stair ja hylyt |
| star_iron | 2 | 2 | 11 | 0 | Starfall Hollow, Fallen Starwatch |
| rough_garnet | 2 | 1 | 3 | 0 | |
| heartwood | 2 | 0,1 | 0 | 8 (20) | Black Oak Moss, Elder Holt (ei uusiudu) |
| ashlar | 2 | 4 | 2 | 3 (200) | |
| honeycomb | 2 | 14 | 7 | 2 | |
| mirewort, fleece, mushrooms, fly_agaric, pigeon | 1 | 3–8 | 0–10 | 0–2 | |

Hevonen saadaan kesyttämällä villihevonen (`wild_horse` → `horse`, syötti 6 vehnää). Sitä käytetään matkantekoon ja ratsuväkireseptien syötteenä. Hevosille ei ole paikkalähdettä eikä tallirakennuksen tuotantoa.

## 2. Harvinaiset löydöt (`found`): eivät sidottu mihinkään paikkaan

Nämä tulevat **satunnaislöytönä minkä tahansa saman perusaineen keruusta**, kunhan taito riittää. Niitä ei voi osoittaa kartalta eikä omistaa.

| löytö | mistä (minkä keruusta) | taito | todennäköisyys | käyttö |
|---|---|---|---|---|
| veined_marble | stone | 40 | 3 % | 4 suurrakennusta (19) |
| spring_crystal | water | 50 | 2 % | 3 suurrakennusta (6) |
| amberheart | wood | 60 | 2 % | 2 suurrakennusta (6) |
| isinglass | fish | 35 | 2 % | 2 suurrakennusta (8), 1 resepti |
| sunwheat | wheat | 70 | 2 % | great_granary (2) |
| old_relic | bones | 30 | 2 % | black_library, cathedral |
| heartwood | wood | 40 | 3 % | 8 rakennusta (+ 2 paikkaa) |
| whalebone | fish (seafaring) | 6 | 5 % | 5 rakennusta (180) + grey_whale |
| rough_garnet, star_sapphire, deep_adamant | stone/iron_ore | 30–60 | 2–3 % | koruja ja aseita |
| pearl, black_pearl, coral, ambergris | fish | 3–50 | 2–5 % | vähän tai ei mitään |
| saffron, angelica, truffle, mandrake | berries, herbs | 30–40 | 3–5 % | 0–1 reseptiä |
| stormwood | wood | 80 | 1 % | ei käyttöä |

## 3. Havainnot

1. **Kaikki rakentaminen on kiveä ja lankkua.** Kivi on 109:ssä ja lankku 115:ssä rakennuksessa (146:sta). Kiveä on 21 paikassa ja lankkua saa kaikesta puusta, joten sijainnilla ei ole juuri väliä. Tämä on pääsyy siihen, että "on sama, missä sun maaläntti on".
2. **Suurrakennusten harvinaiset aineet ovat satunnaislöytöjä kaikkialta.** Marmori löytyy mistä tahansa kivestä ja kristalli mistä tahansa vedestä (41 paikkaa). Paikkaa, jota himoita, ei ole. Tämä on täsmälleen sama ongelma kuin `docs/grand-strategy.md` §9:ssä ("osa harvinaisista vain yhdessä paikassa kartalla").
3. **Rautaa (7 paikkaa) ja tähtirautaa (2) lukuun ottamatta strategisia pullonkauloja ei ole.** Iron_ingotia saa valmiina neljästä paikasta ja hirviöiden pudotuksista, mikä heikentää pullonkaulaa entisestään.
4. **Kuolleita resursseja:** berries (5 paikkaa, 0 reseptiä), mushrooms, acorns (1), salt_meat (3 paikkaa, 0), cask_ale, coronet, stormwood ja truffle. Ne ovat syötävää tai aarteita, mutta tuotantoketjussa niillä ei ole roolia.
5. **Kapeat ketjut:** galenalla (lyijy) on 2 paikkaa, lead_mine-rakennus ja vain yksi resepti. Clay on yhdessä paikassa (Mirelake) ja kolmessa rakennuksessa. Kumpikin on pieni pullonkaula, mutta kukaan tuskin haluaa sitä.
6. **Hevosilla ei ole maata.** Ne tulevat villinä kaikkialta (pasture, wilds, fields).

## 4. Ehdotukset (Ossin linja: aidot aineet, kaivokset alueille, harvinaiset tavoiteltaviksi)

**R1. Sido jokainen suurrakennusten harvinainen aine yhteen tai kahteen nodeen.** Tämä on tärkein muutos.
- Muuta `found` paikkalähteeksi (`resources` world.jsonissa, pieni `regen_per_day` ja `held: true`) yhdessä tai kahdessa paikassa, esim.:
  - veined_marble → yksi louhos (esim. The Giants' Delf tai uusi "marmorivuori")
  - spring_crystal → yksi lähde (The Hollow Altar tai uusi)
  - amberheart → The Elder Holt
  - isinglass → The Eel-Garth tai Pearl Shoals
  - sunwheat → yksi pelto (esim. The Sunk Meadow)
- Säilytä tarvittaessa pieni satunnaislöytömahdollisuus muualla (esim. 0,5 %), jottei kukaan jää kokonaan ilman. Pääsääntöisesti aine on kuitenkin omistettavan paikan takana.
- Paikalle voi rakentaa erikoiskaivoksen (`needs_land: veined_marble` jne.), kuten iron_mine nyt.

**R2. Hajauta rakentamisen perusaineita.** Iso osa rakennuksista voisi vaatia kiven ja lankun lisäksi alueellista ainetta: forge-polku rautaa tai hiiltä, faith luuta tai hautakultaa, sea suolaa, pikeä ja kalaa, trade mausteita ja silkkiä. Polun valinta sitoutuu silloin maahan. Lähde liikkeelle muutamasta polusta, ei kaikista kerralla.

**R3. Strategiset aineet avaamaan yksiköitä ja sotaa.** Hevonen (ratsuväki), rauta tai teräs (raskas jalkaväki) ja tähtirauta (parhaat aseet). Ilman ainetta yksikköä ei saa, ja aine saadaan maasta tai kaupasta. Hevosille laidunpaikka tai talli, jolla on tuotanto (stable, nyt pelkkä station).

**R4. Ylellisyysaineet tarpeeksi.** Mausteet, viini (spirit), silkki ja turkikset nostavat mielialaa ja renownia, ja niitä saa pääasiassa kaupasta. Tämä antaa karavaaneille syyn kulkea (`docs/grand-strategy.md` §10). Kuolleille resursseille (berries, mushrooms jne.) annetaan rooli tai ne jätetään pelkäksi ruoaksi.

**R5. Tarkista w1:n oikea kartta.** Tämä inventaario on `content/world.json`:sta. Aja sama skripti w1:n `state.json`:sta ja katso, mitä paikkoja on lisätty ja kuka omistaa mitkäkin harvinaiset lähteet.

## 5. Päätökset (Ossi, 30.11.2026)

- **Kukin harvinainen aine kahteen paikkaan**, tai vaihtoehtoisesti todennäköisyys, jolla uusi node saa sen. Määrä riippuu pelaajamäärästä. Koska kartta kasvaa faktioiden mukana, sääntö kannattaa tehdä skaalautuvaksi: esim. noin kaksi lähdettä per harvinainen aine pohjakartassa, ja kun kartta laajenee uudelle faktiolle, uusi node saa harvinaisen lähteen pienellä todennäköisyydellä.
- **Alkupään rakennukset eivät tarvitse alueellisia aineita**, jotta peli pääsee vauhtiin. **Myöhemmät tarvitsevat**, jotta tarvetta syntyy. Raja on esim. polun rankki 10 tai suurrakennukset ja niiden jälkeiset.
- **Balanssi on vaikea, mutta sitä on helppo korjata jälkikäteen.** Jos tilanne näyttää pahalta, lähteitä voi lisätä kartalle kauden aikana (Logos tai käsin `state.json`:iin). Pohja rakennetaan nyt valmiiksi seuraavaa kautta varten.
- **Satunnaislöytö muualla jää**, mutta pieneksi, jottei talous paisu: esim. nykyisestä 2–3 %:sta noin 0,5 %:iin, ja taitoraja pysyy. Hyvä puoli on, että löytäjä voi myydä aineen muille, joten löydöt tuovat kauppaa. Seuraa health-raportista, kuinka paljon harvinaisia aineita kertyy kauden aikana, ja laske todennäköisyyttä, jos niitä alkaa kasautua.

### Toteutus

> **Live w1:ssä 30.11.2026** (Ossi: "voidaan laittaa ne liveksi jo, tässä samalla testataan seuraavaa seasonia varten"). Lähteet (1/pv, max 10, 3 h kappale, `held`): marmori Giants' Delf + Split Crag, kristalli Highfold + Low-Water, amberheart Elder Holt + Grey Hanger, isinglass Mirelake + Wendle Ford, sunwheat Lammas + Sunk Meadow, old_relic Kings' Barrow + Wolf-Queen's Cairn. Kaikki valittiin vapaista nodeista, jotta niistä tulee maakisa. `found` 2–3 % → 0,5 %, taitorajat ennallaan. Kohdat 2–4 ovat vielä tekemättä. Seuraa health-raportista, kuka ne valtaa ja nousevatko suurrakennukset.


1. Muuta suurrakennusten harvinaiset aineet (veined_marble, spring_crystal, amberheart, isinglass, sunwheat, old_relic) `found`-löydöistä paikkalähteiksi kahteen nodeen kullekin `content/world.json`:ssa (`held: true`, pieni regen). Säilytä `found` muualla pienemmällä todennäköisyydellä (noin 0,5 %).
2. Lisää kartan laajennukseen (uusi faktio, uudet nodet) todennäköisyys harvinaiselle lähteelle.
3. Lisää alueellinen aine rakennuksiin, joiden `path_rank` ≥ 10, sekä suurrakennuksiin. Alkupään rakennukset pysyvät kivessä ja lankussa.
4. Tarvittaessa kaivosrakennus kullekin aineelle (`needs_land`).

## Liite: komento

`python3 docs/research/balance/resources.py` tulostaa taulukon (resurssi, paikat, regen, rakennuslähteet, hirviöt, löytötodennäköisyys ja käyttö).
