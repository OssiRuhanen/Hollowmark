# Hollowmark – päätöslista (silmäile 5 min)

Uusi repo: `/home/ossi/projects/hollowmark` (paikallinen, ei GitHubia vielä).

## Perusta
1. Rust, yksi kieli moottorille. Web-viewer (TypeScript, ei raskasta frameworkia).
2. Pelimoottoriperiaate: validoidaan vain ulkoa tuleva (hahmon toiminto, myöhemmin postilaatikko). Ei historian tarkastuksia, hasheja tai evidenssiä pelisilmukassa.
3. Tila = yksi tallennus (SQLite tai JSON-snapshot). Tapahtumaloki append-only arkisto, ei replay-vaatimusta. Muisti osa tilaa.
4. Tick ≈ 1 h. Toiminnoilla kesto. Hahmo päättää, kun edellinen toiminto valmistuu tai jokin keskeyttää.
5. Ohjainrajapinta: näkymä ulos, toiminto sisään. Sama Lunalle, Layalle, testiohjaimelle ja myöhemmin etäpelaajille. Päätöksillä määräaika.

## Maailma
6. Fantasia (D&D/LOTR). Aloitus: kaksi kylää, ihmiset ja Necropolis (vihamieliset), noin 6 LLM-hahmoa, max 24 myöhemmin. Lisäksi sääntöpohjaisia olentoja (luurangot, eläimet).
7. Kartta: nimetyt paikat + koordinaatit + reitit, matka-aika etäisyydestä.
8. Raha alusta asti. Kevyet tarpeet (nälkä/jano taustalla, ruokaa saa kohtuullisesti).
9. Resurssit alueellisia ja uusiutuvia, rakennukset ja reseptit dataa (`content/`). Rakentaminen kuluttaa materiaalia, rakennus tuottaa jotain.
10. Taidot kasvavat tekemällä. Ammattinimike seuraus, ei valinta.
11. Sopimukset, lupaukset ja velat moottorin objekteja. Rikkominen sallittu, maine kärsii.
12. Factionit ja hallintotapa dataa (despootti, neuvosto…), yhteiset tavoitteet factionilla.
13. Taistelu ja ryöstö sääntöjen ja nopan mukaan. Pysyvä kuolema.

## Hahmon ajattelu
14. Yö (Astra): reflektio → muistot (tapahtumat, suhteet, tieto, kokemukset) → tavoitteet → huomisen suunnitelma vapaana tekstinä.
15. Päivä (Luna): kompakti näkymä (tavoite muutama tuhat merkkiä). Mukana oma tila, paikka, läsnäolijat, MAHDOLLISET toiminnot tässä ja nyt, suunnitelman kohteet "puuttuu X" -vihjeineen, edellisen hylkäyksen syy.
16. Havainnointi kuuluu näkymään eikä ole toiminto. Ei piilovalikoita. Hahmo valitsee toiminnon listasta parametreineen ja kirjoittaa lyhyen perustelun (tallennetaan, näkyy frontissa).
17. Keskustelu on yksi toiminto: lyhyt vuoropuhelu saman tickin aikana, voi tuottaa sopimuksen.
18. "Keksi"-toiminto: vapaa kuvaus tallentuu ehdotukseksi myöhemmälle Logosille.

## Yön toimitus (tämä yö)
19. Moottori, sisältö, Luna/Astra-ohjain Hermesin kautta, sessioajuri (N tickiä → tallennus → world health -yhteenveto), web-viewer (kartta, hahmosivu, aikajana).
20. Testaus oikeilla Luna-kutsuilla lyhyissä sessioissa. Tavoite on nähdä hahmojen rakentavan, valmistavan ja käyvän kauppaa, ei vain liikkuvan.
21. EI tänä yönä: Logos, tarkastelijat, DM, labra, postilaatikko, kaverit, etäpelaajat. Arkkitehtuuri jättää näille paikan.
22. Vanhaan maailmaan, sen palveluihin ja dataan ei kosketa.

## Paisumisen esto (kirjataan repon AGENTS.md:hen)
23. Testejä ja tarkistuksia vain havaitun bugin tai keskeisen säännön perusteella. Ohjeet lyhyitä ja pelikeskeisiä. Passiivisuus on vika. Koko näkyy world healthissa.

## Myöhemmin: paikkashardit (2026-10-15)

Hahmot vaikuttavat toisiinsa vain samassa paikassa (puhe, anto, kauppa,
varasto). Tick voidaan jakaa paikan mukaan shardeihin: jokainen shard ajaa
oman ketjunsa (päätös → toteutus → uusinta → keskustelu) muista riippumatta,
shardin sisällä toteutus on peräkkäinen. Matkalla olevat eivät päätä;
luurangot ja ryöstöt pysyvät yhteisessä sääntövaiheessa tickin alussa.
Ensimmäinen askel tehty: mallikutsut ajetaan työjonossa (16 rinnakkain)
erien sijaan.

Tarkennus (katselmointi 2026-10-15): paikat eivät ole täysin riippumattomia.
Minionikomennot, neuvoston maksut ja factionin suhteet vaikuttavat muihin
paikkoihin. Pidetään malli "rinnakkaiset mallikutsut, sitten muutokset
sarjassa yhdessä vaiheessa"; jos viive joskus vaatii, ajastetaan vain
keskustelut ja uusinnat erikseen, ei maailman muutoksia.
