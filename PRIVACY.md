# Privātuma politika

Šī politika apraksta, kā `vid-eds-mcp` apstrādā datus tavā datorā vai organizācijas serverī. Projekta uzturētāji nenodrošina kopīgu EDS starpniekserveri. Programma nesūta viņiem pieprasījumus, dokumentus, lietošanas statistiku vai kļūdu ziņojumus.

## Kādi dati tiek apstrādāti un kāpēc

| Darbība | Dati un saņēmēji |
| --- | --- |
| Veidlapu meklēšana | Serveris no `eds.vid.gov.lv` lejupielādē publisko Swagger aprakstu bez EDS talona. Meklēšanu veic lokāli. VID redz savienojuma IP adresi un programmas versiju. |
| Datu lasīšana | Serveris nosūta VID pieprasījumam vajadzīgos parametrus un EDS piekļuves talonu, izmantojot HTTPS. MCP klients saņem rezultātu, kurā var būt identifikatori, kontaktinformācija, nodokļu summas, darba attiecību dati vai pielikumu saturs. |
| Priekšskatījums | Melnraksta laukus serveris pārbauda lokāli pēc VID shēmas. Ja ieslēgta dzēšana, tās priekšskatījumam serveris no VID nolasa dokumenta datus un saturu. |
| Apstiprināta darbība | Melnraksta izveidei serveris nosūta VID ievadītos datus. Pārbaudei vai dzēšanai izmanto dokumenta identifikatoru. Pirms dzēšanas serveris vēlreiz nolasa dokumentu. Dokumenta iesniegšanu veic pats EDS. |

Pārskatos un dokumentu sarakstos serveris atgriež tikai iepriekš atlasītus laukus. Veidlapu saturā tas izlaiž Swagger shēmā neaprakstītus laukus, dokumenta UID, nodokļu maksātāja kodu (`NmrKods`) un atpazītos personas kodu laukus. Dati joprojām var saturēt vārdus, kontaktinformāciju, kontu numurus, darījumu partneru identifikatorus un brīvi ievadītu tekstu. Pielikumu sarakstā var redzēt failu nosaukumus. Lai saņemtu pašu failu - tas ir jāpieprasa atsevišķi.

MCP klients var nosūtīt rīku argumentus un atbildes modeļa pakalpojuma sniedzējam. Pirms darba ar personas datiem pārbaudi klienta, modeļa un servera uzturētāja piekļuves un glabāšanas noteikumus. Iegūsti tikai uzdevumam vajadzīgos datus. Neievadi piekļuves talonus vai atslēgas sarunā ar modeli.

## Glabāšana un dzēšana

- Serveris neveido dokumentu datubāzi un neraksta pieprasījumu vai atbilžu saturu žurnālos. Publiskais katalogs paliek procesa atmiņā līdz tā apturēšanai.
- Apstiprināšanai serveris atmiņā glabā līdz 64 priekšskatījumu identifikatoriem, izveides laikiem un kontrolsummām. Identifikators ir derīgs līdz 10 minūtēm un izmantojams vienreiz. Pēc derīguma beigām ieraksts var palikt atmiņā, līdz to aizstāj jaunāks ieraksts vai process beidzas.
- Lai iztīrītu servera atmiņā glabātos ierakstus, apturi procesu. Lai pārtrauktu piekļuvi, izņem piekļuves datus no konfigurācijas faila un vides mainīgajiem, atsauc EDS talonu un nomaini koplietoto HTTP atslēgu. HTTP klienti ar vienu atslēgu izmanto vienu EDS identitāti.
- Procesa apturēšana neizdzēš dokumentus EDS, saglabātos failus, klienta sarunu vēsturi vai infrastruktūras žurnālus. Šos datus pārvalda attiecīgi VID, lietotājs, klienta pakalpojuma sniedzējs vai servera uzturētājs.

## Jautājumi un pieprasījumi

Par piekļuvi saviem datiem, to labošanu vai dzēšanu sazinies ar tās sistēmas uzturētāju, kurā dati glabājas. Par EDS datiem sazinies ar [VID](https://www.vid.gov.lv/). Vispārīgus jautājumus par programmu vari uzdot [projekta publiskajā pieteikumu sadaļā](https://github.com/AVilums/vid-eds-mcp/issues). Nepublicē personas datus, dokumentus, sarunu izdrukas vai piekļuves datus.
