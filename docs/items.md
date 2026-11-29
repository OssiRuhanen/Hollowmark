# Itemisaatio ja combat: suunnitelma (branch `items`, 16.11.2026)

Ossin suunta: Diablo-tyyliset prefix- ja suffix-modifierit, paljon niitä, jotta RNG:stä tulee
oikea tunne. Rare-esineet vasta 80 skillillä, GM-tason (100) tekemät vielä vähän parempia, ja
niissä pieni mahdollisuus uniqueen. Uniquet ovat poolissa valmiiksi tehtyjä esineitä, joilla on
jotain erikoisempaa. Combat laajenee samaan aikaan, koska modifiereilla on merkitystä vain, jos
taistelu käyttää niitä. Taistelun tyyli (D&D vs. hack and slash) haetaan replayn avulla.

Tämä on luonnos, ja **Ehdotus** tarkoittaa, että asia odottaa Ossin kantaa.

**Ossin päätökset 25.11.2026:** (1) magic jo varhain: kyllä; (2) saaliit lordeilta, lohikäärmeeltä
ja vahvoilta pedoilta: kyllä; (3) taitomodifierit (+stealth, +stealing, +haggle): kyllä;
(4) hp:n skaalaus 4–6 kierroksen taisteluihin: kyllä. Kohdan 8 askeleet 1–2 tehty samana päivänä.

## 1. Mitä on nyt

- **Tavalliset esineet** (`content/items.json`): 40 asetta, 14 panssaria, 2 kilpeä,
  17 wardia (amuletin kaltaisia: kellot, torcit, reliikit) ja 8 ammusta. Taistelussa käytetään
  vain `power`-arvoa (+ `parry`, `pierce`, `hews`, `drains`, `bulk`). Ase lyö
  2d(2×power), ja panssari, kilpi ja ward nostavat AC:ta.
- **Mestariteokset** (`World.works`, `content::work_def`): GM-tason (100) tekemillä kestotavaroilla on
  tasot masterwork 88 % / exceptional 10 % / legendary 2 %. Taso kertoo kaikki
  luvut samalla kertoimella (+30/60/100 %). Nimessä on tekijä, ja sivulla esine hehkuu. w1:ssä
  näitä on 0, joten järjestelmän voi vaihtaa vapaasti.
- **Combat** (`src/combat.rs`): kierroksia, d20 + hit vs AC, vahinkonopat + bonus,
  `crit` (telling blow), myrkky (`venom`), elämän imu (`drain`), panssarin läpäisy (`pierce`)
  sekä tehot epäkuolleita (hallowed), petoja (baned) ja peikkoja (steeled) vastaan. Elementtejä
  ja resistanssejä ei ole. Taistelut loppuvat yleensä 2 kierrokseen.
- **Olennot** (`content/creatures.json`): `strength` + `loot`. Ei elementtejä.

## 2. Harvinaisuus ja kuka sitä voi tehdä

Esineen taso (item level) on **tekijän taito** valmistushetkellä. Se rajaa, mitkä
modifier-tierit voivat tulla (kuten Diablon ilvl).

| Harvinaisuus | Modifierit | Kuka | Ehdotus todennäköisyydeksi |
|---|---|---|---|
| Normal | 0 | kaikki | loput |
| Magic (sininen) | 1–2 (enintään 1 prefix + 1 suffix) | kuka tahansa, joka ylittää reseptin vaatimuksen | (taito − reseptin min) / 200, max 30 % |
| Rare (keltainen) | 3–5 (enintään 3 + 3) | taito 80+ | 10 % 80:ssä → 25 % 99:ssä |
| GM-teos | rare tai magic, aina vähintään magic | taito 100 | rare 40 %, magic 60 %; tierit ylöspäin (kohta 3); tekijän nimi |
| Unique (kulta) | kiinteät + erikoisvoima | GM, pieni rolli; myös lordien ja lohikäärmeen saaliina | 2 % GM-teoksista |

**Ehdotus:** magic jo varhain, jotta RNG näkyy heti eikä vasta, kun joku saavuttaa 80:n.
Muuten pelaajat näkevät järjestelmän vasta viikkojen päästä, kuten GM-teosten kanssa kävi.

**Ehdotus:** saaliit. Lordit, lohikäärme ja vahvat pedot pudottavat magic- tai rare-esineen
(lordit voivat pudottaa myös uniquen). Silloin taistelulla on syy, joka ei ole kolikko, ja
seppien ja kauppiaiden rinnalle syntyy seikkailijan polku.

## 3. Modifier-tierit

Jokaisella modifierilla on 3–4 tieriä. Tier rajataan esineen tasolla, ja arvo rollataan tierin
välistä.

| Tier | Esineen taso (tekijän taito) |
|---|---|
| I | 0+ |
| II | 40+ |
| III | 70+ |
| IV | 100 (vain GM-teokset ja uniquet) |

GM-teos rollaa tierin kahdesti ja pitää paremman. Siksi se on "vähän parempi" ilman omaa sääntöä.

## 4. Modifier-pooli (luonnos)

Nimet ovat englanniksi, koska peli on englanniksi. Arvot ovat suuntaa antavia: tasapaino
haetaan replaylla ja labeilla. Merkintä I–IV kertoo arvon tiereittäin.

### Aseiden prefixit

| Nimi | Vaikutus | I / II / III / IV |
|---|---|---|
| Sharp, Keen, Cruel, Merciless | +% vahinko (enchanted) | 10 / 25 / 45 / 70 % |
| Heavy, Brutal, Massive | +flat vahinko | +1 / +3 / +5 / +8 |
| True, Accurate, Unerring | +osuma (hit) | +1 / +2 / +3 / +5 |
| Burning, Fiery, Blazing, Infernal | lisää tulivahinkoa | 1–4 / 2–8 / 4–14 / 6–20 |
| Chilling, Frozen, Glacial | lisää kylmävahinkoa, hidastaa (−1 hit kohteelle 1 kierroksen ajan) | 1–3 / 2–6 / 3–10 / 5–15 |
| Sparking, Storm-, Thundering | lisää salamavahinkoa, laaja haarukka | 1–6 / 1–12 / 2–20 / 3–30 |
| Venomous, Toxic, Virulent | myrkkyä joka iskulla (venom ilman päällystettä) | 1 / 2 / 3 / 5 per kierros |
| Holy, Sanctified | lisää pyhää vahinkoa (vain epäkuolleisiin) | 2–6 / 4–12 / 8–20 / 12–30 |
| Piercing, Rending | panssarin läpäisy | 1 / 2 / 4 / 6 |
| Vampiric, Leeching | elämän imu % vahingosta | 3 / 6 / 10 / 15 % |

### Aseiden suffixit

| Nimi | Vaikutus | I / II / III / IV |
|---|---|---|
| of Precision / of Deadliness | crit-alue (telling blow) +1 | 1 / 1 / 2 / 3 |
| of Slaughter | telling blow -vahinko +% | 25 / 50 / 75 / 100 % |
| of Swiftness | % mahdollisuus iskeä kahdesti kierroksessa | 5 / 10 / 15 / 25 % |
| of the Beastslayer | +% vahinko petoihin | 25 / 50 / 80 / 120 % |
| of the Undying's Bane | +% vahinko epäkuolleisiin | 25 / 50 / 80 / 120 % |
| of the Headsman | +% vahinko ihmisiin | 10 / 20 / 35 / 50 % |
| of Wounding | verenvuoto: kohde menettää 1–3 hp per kierros 3 kierroksen ajan | 1 / 2 / 3 / 4 |
| of Reach | iskee avauskierroksella (kuten keihäs) | – / kyllä / kyllä / kyllä |
| of the Thief | +stealing-taito, kun asetta kantaa | +3 / +6 / +10 / +15 |
| of Endurance | kuluminen −% | 25 / 50 / 75 / 100 % |

### Panssarin, kilven ja wardin prefixit

| Nimi | Vaikutus | I / II / III / IV |
|---|---|---|
| Sturdy, Strong, Fortified, Impregnable | +% puolustus (AC:n panssariosuudesta) | 15 / 30 / 50 / 80 % |
| Studded, Plated | +flat AC | +1 / +2 / +3 / +4 |
| Ember-, Flamewarding | tuliresistanssi | 10 / 20 / 35 / 50 % |
| Frost-, Wintersward | kylmäresistanssi | 10 / 20 / 35 / 50 % |
| Grounded, Stormward | salamaresistanssi | 10 / 20 / 35 / 50 % |
| Antidotal, Cleansing | myrkkyresistanssi | 15 / 30 / 50 / 75 % |
| Prismatic, Warded | resist all | 5 / 10 / 15 / 25 % |
| Light, Supple | bulk −1 (kevyempi liikkua ja hiipiä) | – / −1 / −1 / −2 |

### Panssarin, kilven ja wardin suffixit

| Nimi | Vaikutus | I / II / III / IV |
|---|---|---|
| of the Bear / of the Giant | +max health | +5 / +10 / +18 / +30 |
| of Regeneration | hp per kierros | 1 / 2 / 3 / 5 |
| of Thorns | heijastaa lähi-iskusta flat-vahinkoa | 1–3 / 2–6 / 4–10 / 6–15 |
| of Deflection | −flat vahinko jokaisesta iskusta | 1 / 2 / 3 / 5 |
| of Evasion | % mahdollisuus väistää isku kokonaan | 3 / 6 / 10 / 15 % |
| of the Hearth | toipuu taistelun jälkeen nopeammin (+heal/h) | +1 / +2 / +3 / +5 |
| of the Shadow | +stealth | +3 / +6 / +10 / +15 |
| of the Silver Tongue (vain ward) | +haggle/charm (kaupat, suostuttelu) | +3 / +6 / +10 / +15 |
| of the Mule | +kantokyky | +5 / +10 / +20 / +30 |
| of Endurance | kuluminen −% | 25 / 50 / 75 / 100 % |

Ase saa ase-poolista ja panssari, kilpi tai ward puolustus-poolista. Wardit saavat lisäksi
resist all-, skill- ja silver tongue -modifierit, eli ne toimivat kuin sormukset ja amuletit.

**Ehdotus:** taitomodifierit (+stealth, +stealing, +haggle) mukaan. Silloin esine vaikuttaa
muuhunkin kuin taisteluun, ja varkaat, kauppiaat ja vakoojat haluavat niitä. Myöhemmin
työkaluille voisi tehdä oman poolin (työnopeus, saalis, kuluminen).

## 5. Uniquet

Ne ovat valmiita esineitä tiedostossa `content/uniques.json`: kantaesine, kiinteät modifierit
ja yksi erikoisvoima, jota rollatuista ei saa. Kukin on maailmassa kerran (kuten reliikit):
kun se on syntynyt, sitä ei voi tehdä uudelleen, ja se tuo renownia. Esimerkkejä:

- **Emberwake** (longsword): +60 % vahinko, 6–20 tuli. Jokainen telling blow sytyttää kohteen
  (palaa 3 kierrosta).
- **The Widow's Kiss** (stiletto): myrkky 5. Iskusta piilosta kohde ei voi paeta.
- **Rimeheart** (lamellar): 50 % kylmäresistanssi, +30 hp. Lähi-iskijä jäätyy (−2 hit).
- **Gravecaller's Bell** (ward): kaatuneet viholliset nousevat taistelun ajaksi omalle puolelle.
- **The Unbroken** (tower_shield): yksi isku per taistelu torjutaan kokonaan, ei kulu koskaan.
- **Saltwind** (harpoon): heitetään ja palaa käteen, iskee kahdesti avauskierroksella.

Erikoisvoimat ovat moottorissa geneerisiä verbejä (ignite, freeze_on_hit, raise_fallen,
block_once, double_open), ja nimet ja arvot ovat contentissa. Siten Logos voi lisätä uniqueja
koskematta koodiin.

## 6. Mitä combat tarvitsee

1. **Vahinkolajit:** physical, fire, cold, lightning, poison, holy. Isku on lista
   (laji, määrä). Resistanssit vähentävät oman lajinsa osuuden, ja physicaliin vaikuttaa AC ja
   deflection.
2. **Fighter saa uudet kentät:** `dmg_pct`, `adds` (laji → nopat), `resist` (laji → %),
   `max_hp`, `regen`, `thorns`, `evade`, `double`, `bleed`, `slay` (laji → %). Ne lasketaan
   kantavien esineiden modifierien summana.
3. **Olennot saavat elementtejä contentissa:** lohikäärme tulta, wraith kylmää, suon olennot
   myrkkyä, myrskylordi salamaa. Ilman niitä resistansseilla ei ole kysyntää. Tämä
   on tärkein yksittäinen kohta: ensin uhka, sitten suoja.
4. **Taistelun kesto:** nyt 2 kierrosta. Kun vahinko kasvaa modifiereista, taisteluista tulee vielä
   lyhyempiä, jollei hp skaalaudu. **Ehdotus:** hp:tä nostetaan (taidon ja max health -modifierien
   kautta) niin, että tasaväkinen taistelu kestää 4–6 kierrosta. Silloin regen, bleed, myrkky ja
   thorns ehtivät vaikuttaa.
5. **Replayn data:** iskut tallennetaan objekteina, joissa ovat vahinko lajeittain, torjuttu
   osuus, crit, väistö ja proc-vaikutukset, ja jokaisen taistelijan varusteet. Replay näyttää
   iskut värein lajin mukaan ja uniquen procit.

## 7. Miten malli näkee tämän (prompti pysyy kompaktina)

- Esineen nimi kertoo luonteen: "Fiery Longsword of Swiftness", "Rare: Grim Bite (longsword)".
  Moottori tekee rarelle kaksiosaisen nimen poolista, kuten Diablossa.
- Päiväprompti ei listaa modifiereita. Taistelun strategiarivi näyttää summat, kuten
  nyt (hit, nopat, AC) + resistanssit + elementit.
- Yöllä hahmo, jonka ammatti tekee aseita tai panssaria, näkee rivin: paras tekemänsä
  esine ja mitä rare vaatii (80).
- **Toivottavuus:** mainissa (5652b59) "better than yours" ja käytössä olevan varusteen
  myyntikielto nojaavat `gear()`-valintaan, joka vertaa vain `power`-arvoa. Kun modifierit
  tulevat, `gear()` tarvitsee pisteytyksen: odotettu vahinko kierroksessa ja selviytyminen
  hahmon taidoilla, resistanssit uhkien mukaan. Sama luku valitsee käytettävän esineen,
  merkitsee paremmat kaupassa ja estää myymästä parasta.
- Kauppa: esineen arvo kasvaa modifierien mukaan, joten markkina ja kauppiaat hinnoittelevat sen
  itse. Sivustolla esineen kortti näyttää kaikki modifierit ja värin.

## 8. Toteutusjärjestys branchissa

1. **(tehty 25.11.)** Data: `content/affixes.json` (poolit kohdan 4 mukaan) ja `content/uniques.json`; `Work`
   saa `rarity`, `affixes` (id, tier, arvo) ja `unique`, ja `work_def` laskee ItemDefin
   modifiereista. GM-tasot (masterwork/exceptional/legendary) korvataan.
2. **(tehty 25.11.)** Rollit valmistuksessa (`actions::masterworks` → yleinen `roll_item`) kaikille
   kestotavaroille kohdan 2 todennäköisyyksillä.
3. **(tehty 26.11.)** Combat: vahinkolajit, resistanssit, uudet Fighter-kentät, olentojen elementit ja hp-skaalaus.
4. **(tehty 26.–29.11.)** Replay ja tapahtumadata objekteiksi, sivuston esinekortti väreineen.
5. **(tehty 29.11.)** Saaliit lordeilta, lohikäärmeeltä ja vahvoilta pedoilta.
6. Labi: w1:n kopio uudella koodilla. Mitataan taistelujen kesto, aseiden ja panssarien kauppa,
   seppien tilaukset ja raidit.

Tila 25.11.: rollit ovat `actions::masterworks`/`roll_gear`. Tehot, joille esineellä on jo kenttä
(power, parry ei, pierce, drains, reach, deft, charm, haggle, carry, work, wear, bulk), toimivat heti.
Muut (dmg, hit, elementit, resistit, hp, regen, thorns, deflect, evade, crit, double, bleed, slay_*,
stealth, heal_h ja uniquejen `gift_*`) ovat `ItemDef.mods`:ssa ja odottavat combatia (kohta 3).
Vanhat masterwork-tierit jäävät vain kestotavaroille, joilla ei ole affix-poolia (aarteet).
Uniqueihin lisättiin kolme käsityö- ja kauppapolun esinettä (Hand of the Hearth, Golden Reed,
Wanderer's Wain) ja yksi varkaan (Quiet Eye); niiden lahjat ovat vielä vain nimiä.

Tila 26.11.: kohta 3 tehty ruutukentän kanssa (commitit `Fights on a field of squares` ja tämä).
Taistelu on nyt ruudukolla ja maastolla (src/field.rs). Combat lukee aseen `Arm.mods`:n ja
puettujen `Fighter.mods`:n: elementit ja resistit, holy, poison ja bleed kolmen kierroksen
vaurioina, slay_*, crit_pct, double, hp, regen, thorns, deflect ja evade; hit, dmg ja crit
menevät aseen lukuihin. Uniquejen lahjoista toimivat ignite, no_flight, freeze_on_hit,
block_once ja double_open. Olennoilla on `mods` content/creatures.json:ssa (drakit ja wyrmit
tulta, wightit ja Rime-Jarl kylmää, basiliski ja ruttolaiset myrkkyä, noita ja varikset
salamaa, peikot regen). Kalibrointi: voittotodennäköisyydet ihmisten kesken ennallaan,
tasaväkinen taistelu 6–9 kierrosta (hp:tä ei tarvinnut vielä nostaa), peikko ja forge-wight
hieman vaikeampia. Auki: `stealth`- ja `heal_h`-modit, lahjat raise_fallen, teach, draw_crowd,
no_toll ja unseen, gear():n kunnon pisteytys (nyt tasatilanteessa arvokkaampi), saaliit (kohta 5).

Tila 29.11.: branch rebasattu mainin päälle (f4f2be40), ja loput tehty:
- **Saaliit (kohta 5):** pedon dropeissa oleva varuste rollataan kuin sen olisi tehnyt kaksi kertaa
  pedon voiman taitoinen käsi (`actions::spoils_gear`). Renown-pedot (glory: wyrmit, jättiläiset,
  warlordit, lordit) jättävät aina yhden magic-esineen lisää, ja taisteluvaihtoehto kertoo sen
  ("magic gear 100%"). Lordi (glory 100) jättää 10 %:lla löytymättömän uniquen, ja vanhan
  lohikäärmeen (Vharrun) luiden seasta löytyy rollattu esine, puolet kerroista unique (`hoard_piece`).
- **Gear score:** `actions::gear_score` punnitsee modit voimaksi (hit ja dmg kuin 1 power, elementin
  noppa viidennes huipustaan, resistit 1/50). Se valitsee käytettävän aseen ja panssarin, "better than
  yours" -merkinnän ja myytävien teosten vertailun. Resistejä ei vielä painoteta uhkien mukaan.
- **Modit `stealth` ja `heal_h`:** puettu stealth lasketaan stealth-tasoiksi kiinnijäämistä vastaan
  (`sly`), ja Hearth-varuste parantaa pisteensä tunnissa (`worn_mod`).
- **Uniquejen lahjat:** `teach` (kantajan työssä oleva crew oppii kuin mestarin vieressä) ja
  `no_toll` (kantaja ei maksa tullia) toimivat. **Ei tehty:** `raise_fallen` (vaatisi taistelijan
  lisäämistä kesken taistelun, ja replay ja tulosten käsittely olettavat kiinteän joukon),
  `draw_crowd` (markkinalla ei ole ostajien virtaa, johon sen voisi kytkeä) ja `unseen` (kiinni
  jäänyt varas nimetään monessa kohdassa, ja naamio putoaa kiinni jäädessä). Nämä joko uutena
  mekaniikkana tai lahjat vaihdetaan contentissa olemassa oleviin voimiin; Ossin päätös.
- **Sivusto:** rollatut esineet näkyvät sinisenä (magic), keltaisena (rare) ja kultaisena (unique)
  kaikkialla, missä ne mainitaan, ja kortti listaa jokaisen voiman sanoin, uniquen lahjan, tekijän tai
  "found as spoils" sekä haltijat. `fog.rs` ei suodata `works`-luetteloa: kaikki näkevät, mitä
  rollattuja esineitä maailmassa on (nimi, voimat, tekijä), mutta haltijat noudattavat fogia
  (inventaariot ja varastot).
- **Promptit:** päivä näyttää vain nimen. Yö listaa kannettujen rollattujen esineiden voimat ja
  60+-taidon vieressä, kuinka usein oma varuste tulee magic- tai rare-tasoisena. Päiväpromptin
  mediaani w1:n kopiolla on 13 576 merkkiä (main 13 608). Gate meni läpi w1:n kopiolla.

Kauden 1 avoimet asiat: kolme lahjaa (yllä), labi (kohta 6) ja resistien painotus uhkien mukaan.
Päivän taisteluriville ei ole lisätty resistejä (kohta 7). Branch täytyy rebasata uudelleen ennen
mergeä, koska main liikkuu päivittäin.

Kohdat 1–2 ja 4 ovat matalan riskin töitä ja onnistuvat agenteilla. Kohta 3 on suunnittelun ydin,
ja se kannattaa tehdä yhdessä replay auki.
