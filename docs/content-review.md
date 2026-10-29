# Sisällön katselmointi: mihin esineet ovat olemassa (29.10.2026)

## 1. Tilanne

- 618 esinettä, 658 reseptiä, 70 rakennusta. Lokakuun 16. päivästä lähtien on tullut 15–30 reseptiä päivässä, suurin osa Logosilta. Mitään ei poisteta.
- Promptit eivät turpoa: hahmo näkee vain oman ammattinsa reseptit (otos 6–12k merkkiä, raja 15k). Moottori ei hidastu. Ongelma on pelisuunnittelussa, ei suorituskyvyssä.
- w1:n koko historiassa: 170 tehtävissä olevaa esinettä ei ole tehty kertaakaan, ja 51 niistä on lisätty 19.–21.10., eli aikaa on ollut yli viikko. Viimeisen 7 pelipäivän crafteista 80 % tuli 18 tuotteesta.

Mittaus: `crafted`-tapahtumien tuotteen nimi verrattuna `items.json`-tiedoston nimiin. Esine lasketaan tarkoitukselliseksi, jos sillä on jokin kenttä arvon, painon ja kulumisen lisäksi, se on jonkin reseptin raaka-aine tai rakennuksen hinta, tai moottori tai muu sisältö viittaa siihen.

| Ryhmä | Kpl | Huomio |
|---|---|---|
| Esine tekee jotain (lukko, hälytin, kantaa, lähettää viestin, kiipeää, piilottaa…) | ~120 | Hyvä. Ongelma on käyttöönotto, ei tarkoitus |
| Raaka-aine/välituote | ~290 | Kunnossa, kun ketjun päässä on jotain tarkoituksellista |
| **Työkalu, joka vain nopeuttaa** (`work` + `skills`) | 109, joista 85:tä ei käytetä mihinkään muuhun | Matalin ryhmä |
| **Ruoka ja juoma** | 71 | Moni on sama nälkä eri nimellä |
| **Ase** | 67 | Monessa vain eri `power`-luku |
| **Aarre** (vain renown/lahja) | 23 | Vain 4 kpl on koskaan tehty |
| **Ward**, jolla vain `power` | ~12 | icon, cope, star_amulet, banner… |

## 2. Mikä tekee esineestä syvän

Esine ansaitsee paikkansa, jos se täyttää vähintään yhden näistä:

1. **Avaa tai estää teon.** Lukko, tiirikka, köysitikkaat, salakuljettajan vyö, saattokirje, viestilintu. Joku muu joutuu reagoimaan siihen.
2. **Toinen ammatti tarvitsee sen.** Tämä on riippuvuus, josta kauppa syntyy (roadmapin "toisistaan riippuvat kilpailijat").
3. **Muuttaa suhteita tai valtaa.** Lahja, sinetöity sopimus, renown, usko tai pelko.
4. **Kuluu ja luo toistuvaa kysyntää.** Ruoka, nuolet, lamppuöljy, rehu.
5. **On ainoa vastaus johonkin uhkaan.** Hopea kuolleita vastaan, kuume-huntu ruttoon, palava ase trolliin.

Pelkkä "+nopeus", "+arvo kolikkoina" tai "+1 power edelliseen nähden" ei riitä. Sellainen esine on vain uusi rivi menussa.

## 3. Ryhmät ja ehdotukset

### A. Työkalut, jotka vain nopeuttavat (85)

Ongelma: hahmo ottaa käyttöön ammatin parhaan työkalun, ja muut kuolevat. Nopeutus ei näy kenellekään toiselle. Esimerkiksi louhinnalla on pickaxe, star_pick, plug_feathers, gin_pole, hoist, windlass, dowsing_rod ja candle_cap, kaikilla eri `work`-kerroin.

Ehdotus: **jokaiselle ammatille yksi perustyökalu ja yksi hieno nopeutustyökalu. Loput saavat kyvyn tai lähtevät.**

| Esine | Kyky, joka tekisi siitä merkityksellisen |
|---|---|
| dowsing_rod | Etsii suonen tai kätkön (explore.json `veins`/`caches`) paikasta, joka on jo tutkittu loppuun |
| spyglass | Näyttää viereisten paikkojen väen ja liikkuvat joukot (fog of war: näkee kauemmas) |
| bloodhound, goshawk | Jäljittää paenneen vangin, varkaan tai naamioituneen (investigation) |
| beast_lure | Houkuttelee pedon paikkaan. Metsästysretki, tai ase toista kylää vastaan |
| eel_trap, seine | Passiivinen saalis yön yli paikassa, jossa se on. Joku voi varastaa sen |
| coracle, keelboat | Pääsy vesipaikkoihin ja oikoreitti (keelboatilla on jo `carry`) |
| horse | Matkanopeus (`travel`), pidetään |
| hoist, gin_pole, windlass | `requires` suurille rakennuksille ja syville kaivoksille. Rakentaja tarvitsee puusepän |
| songbook, silk_harp, great_drum, marionettes, motley, silk_finery | Esitys antaa kuulijoille boonin tai sway'n. Soitin päättää, minkä |
| psalter, paternoster, dressed_altar | Saarnan käännytysvoima (church) |
| stockpot, brew_crock, alembic, crucible | `serves` asemana kotona ilman rakennusta (kuten camp_kettle ja pot_still) |
| seed_drill, bone_meal | Pellon sato kasvaa, eli kuluu kylvössä. Maanviljelijä tarvitsee luita metsästäjältä |
| bellows, tongs | Sepän pajan varusteita: ilman niitä hienot reseptit eivät onnistu |
| hesk_casebook, ansel_ledger, …tally (9 nimettyä) | Todisteita, ei työkaluja. `findings`-tyyppinen tieto jostakusta (pry/tell) |

Kentät `serves`, `requires`, `scales`, `sends`, `carry` ja `travel` ovat jo olemassa. Uutta moottoria tarvitaan suunnilleen kolmeen asiaan: näkökenttä (spyglass), jäljitys ja passiivinen pyydys.

### B. Ruoka ja juoma (71)

Ongelma: cooked_meat, ham, pottage, stew, broth, meat_pie, honey_cake ja waybread ovat käytännössä sama nälkä 35–55. 20 ruokaa on tekemättä.

Ehdotus: **jokaisella ruoalla on rooli**, ja samanroolisista jää yksi tai kaksi:

- **Arkiruoka** (halpa, pilaantuu): bread, cooked_fish, cooked_meat, porridge, broth
- **Matkaeväs** (ei pilaannu, kevyt): nyt ration, waybread, stockfish, jerky, pemmican, trail_cake, biscuit, eli 7 → 3 (waybread, stockfish, pemmican)
- **Talvivarasto** (suolattu tai savustettu): salt_meat, salt_fish, ham, cheese_wheel
- **Juhla** (feast, sway, vieraan boon): roast, boars_head, festival_cake, subtlety, wassail
- **Sotaruoka** (`fight`): berserker_mead, harbour_punch, boars_head
- **Hätäruoka** (köyhän leipä): bark_bread, acorn_cake. Pidetään, ne kertovat nälästä

Yhdistetään tai poistetaan esimerkiksi fritters (ei tehty), stew → pottage, kippers → stockfish, honey_jar (sama kuin honey), pickled_eggs, egg_pie, squab_pie, supper+serve_supper, bramble_jelly.

Syvyys tulee kysynnästä, ei uusista ruoista: **eri kansat haluavat eri ruokia** (Vel haluaa luuta tai verta, Brotherhood viinaa), ja talvi tekee varastosta arvokkaan.

### C. Aseet (67)

Ongelma: miekkoja on 9 (sword, arming_sword, backsword, falchion, longsword, estoc, star_blade, star_greatsword, kings_blade), ja niiden `power` vaihtelee 6:sta 15:een, kaikilla `parry 2`. Keihäitä on 7, heittoaseita 9. 22 asetta on tekemättä.

Ehdotus: **asetyyppiä (arm) kohden 3–4 asetta, joista jokainen on oma valintansa:**

- **kevyt** (`light`, piilotettava, varkaalle ja salamurhaajalle)
- **yhdenkäden** (kilven kanssa)
- **kahdenkäden** (isoin isku)
- **erikoinen**, joka on vastaus johonkin: `hallows` (kuolleet), `pierce` (panssari), `burns` (trolli, rakennukset), `reach`

Esimerkiksi miekat: dagger, sword, longsword (2h), star_blade (pierce, harvinainen tähtirauta), silver_blade (hallows) sekä kings_blade relikkinä. Lähtevät arming_sword, backsword, falchion, estoc ja star_greatsword. Keihäät: hardened_spear, iron_spear, halberd (2h), silver_partisan. Lähtevät lugged_spear, winged_spear ja awl_pike. Heittoaseet: javelins, throwing_knives, fire_flask (burns) ja thunder_pot. Lähtevät staff_sling, war_darts, francisca ja wyrm_javelin.

Syvyys: erikoisuuksien täytyy **purra oikeisiin vihollisiin**. Pitää varmistaa, että `hallows`, `pierce` ja `burns` todella muuttavat taistelua creatures.json:n otuksia vastaan, ja hahmon täytyy nähdä se (yönäkymä: "Vel's dead fear silver").

### D. Aarteet (23, joista 4 tehty)

Aarre antaa nyt renownia, kun se on tallessa, ja luottamusta lahjana. Renown-kisa alkoi vasta tänään (5fabb73), joten osa tulee käyttöön itsestään. Sitä ennen jokainen aarre hyötyisi yhdestä omasta käytöstä:

| Aarre | Oma käyttö |
|---|---|
| coronet | Kruunaa johtajan: hänen dekreettinsä painaa council-äänestyksessä |
| charter | Perustaa markkinan tai oikeuden paikkaan (vapaakauppa, tulli) |
| portrait, effigy | Kuolleen muisto: suhteet häneen säilyvät ja suku muistaa |
| rood, rose_window, book_of_hours | Kirkon saarnat käännyttävät enemmän |
| high_seat, silk_tapestry | Great hallin sway kasvaa |
| goblet, urn, garnet_ring | Sopimuslahja: treaty-pykälä "gift", luottamus kasvaa enemmän kuin kolikoilla |
| trophy, searking_horn | Metsästäjän maine: pedot väistävät tai kansa rohkaistuu |

### E. Wardit, joilla vain `power` (~12)

icon, cope, star_amulet, wyrm_gorget, banner, war_standard, glass_lantern ja saints_bones ovat pelkkää puolustusta. Ehdotus: banner ja war_standard antavat **joukolle** (band) moraalia, icon ja saints_bones kuuluvat kirkolle (sanctuary tai saarna), ja amuletit saavat `wards_poison` tai `wards_fever` -suojan, tai ne yhdistetään.

### F. Esineet, joilla on oikea tarkoitus mutta joita ei käytetä

rope_ladder, sleeping_furs, hide_tent, mastiff, miners_lamp, false_wall, petard, bola, treatises (7), knockout_draught, truth_cordial, saddlebags, beast_chain…

Tarkoitus on olemassa, mutta kukaan ei tiedä tarvitsevansa niitä. AGENTS.md:n mukaan korjataan syy (näkymä, vaihtoehdot, palaute). Esimerkiksi epäonnistumisviestin pitäisi kertoa: "the wall is too high: a rope ladder or grapnel would do". Treatiset (`teaches 20`) ovat oikeasti hyviä, mutta niitä ei ole kirjoitettu kertaakaan. Selvitetään miksi, ennen kuin niitä lisätään.

## 4. Kasvun jarru

- **Logosin sääntö** (`logos/PROMPT.md`): uusi esine tai resepti vain, jos se täyttää jonkin luvun 2 ehdoista, ja mieluiten niin, että jokin käyttämätön lähtee tai yhdistyy samalla. Ensisijaisesti kysyntää (kulutus, rakennukset, tilaukset, uhkat), ei uusia tuotteita.
- **Health-raportti** (`hollowmark health`): rivi "N reseptiä ei tehty 14 päivään". Se on vain tietoa, ei sääntö.

## 5. Järjestys ja tehty

1. **Tehty 29.10.:** karsittiin 22 esinettä ja 22 reseptiä (`content/retired.json`). Kunkin asetaidon taitoportaikko jätettiin ehjäksi, koska se on miekkamiehen ja keihäsmiehen tavoite: välipuolat lähtivät (falchion, backsword, arming sword, lugged ja winged spear, dane axe, staff sling, war darts, horn bow, flight arrows, gilt dagger), ylimmät jäivät (estoc 25, star greatsword, awl pike, partisan, francisca, wyrm javelin, warbow, arbalest). Longsword laskettiin tasolle 15 ja estoc tasolle 25. Ruoista lähtivät fritters, stew, supper, kippers, honey jar, pickled eggs, egg pie, squab pie ja bramble jelly. Ration jäi, koska se on pathfinders' lodgen tuote. Lisäksi motley ja silk finery. Maailman tila siirtyy automaattisesti: poistettu tavara muuttuu lähimmäksi jäljelle jääväksi.
2. **Tehty:** Logosin craft wake syventää eikä lisää. Health listaa reseptit, joita ei ole tehty 14 päivään (`World.made`, näkyy 14 päivää seurannan alusta).
3. **Tehty 29.10.:** spyglass (`sees` 4: päivänäkymässä lähipaikkojen vieraat ja pedot sekä tänne tulevat; kansa tietää), dowsing_rod (`dowses`: suoni loppuun tutkitusta maasta), beast_lure (resepti set_beast_lure, sama riitti kuin carrion reek: kaksi lähintä raadonsyöjää 8 tunnin säteeltä tulee paikalle). Samana iltana: eel_trap, seine ja snare (`fills`: maahan jätettynä nostavat aamulla saalista viereensä, kuka tahansa voi viedä), bloodhound (`traces`), goshawk (`sees` 3), rope hoist ja gin-pole raskaiden rakennusten hintaan (great hall, stone wall, wall of skulls / keep, cathedral, black pyramid, Black Library, quarter).
3b. **Tehty:** säilytysastiat (`stores`: jar 12, cask 10, brew_crock 8, crock 6 ruokaa varastossa pilaantumatta), bone meal lannoitteeksi (sow_wheat_manured 4→18), alembic kannettavaksi tislaamoksi (`serves` still), stockpot → camp_kettle.
4. **Aloitettu:** sopimuksiin tavarapykälät (`goods`, `wants`): aarre tai mikä tahansa tavara annetaan tai pyydetään varastosta allekirjoitettaessa, ja aarteen renown siirtyy sen mukana. Muut aarteiden omat käytöt (kruunu, peruskirja, muotokuva) odottavat viikon renown-kisaa.
5. Ruokien ja wardien loput yhdistämiset, kun health-lista kertoo, mitä 14 päivässä ei tehty.
