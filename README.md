# VID EDS Model Context Protocol

[![CI](https://github.com/AVilums/vid-eds-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/AVilums/vid-eds-mcp/actions/workflows/ci.yml)
[![Licence GNU GPL v2](https://img.shields.io/badge/licence-GPLv2-18786d)](LICENSE)
[![M8ven Score](https://m8ven.ai/badge/mcp/avilums/vid-eds-mcp)](https://m8ven.ai/mcp/avilums/vid-eds-mcp?s=readme)

`vid-eds-mcp` ir neoficiāls MCP serveris [VID Elektroniskās deklarēšanas sistēmas (EDS)](https://eds.vid.gov.lv/) lietotājiem. Ar savu klientu vari efektīvi uzmeklēt informāciju, analizēt un izprast pārskatus, deklarācijas un pielikumus, kā arī sagatavot dokumentu melnrakstus iesniegšanai.  **VID EDS API piedāvā `submit` funkcionalitāti, taču dokumentācijā par to nepiemin. Pašlaik, dokumentu iesniegšana notiek manuāli.**

Pirms pieslēgšanās izlasi [privātuma politiku](PRIVACY.md).

## Kā tas darbojas

Lai minimalizētu nepieciešamību uzturēt precīzu APi; funkcionalitāte balstās uz `Swagger` faila izmantošu kā pamatavotu visām rīku darbībām. Kaut kas lidzīgs šādam procesam: [Swagger-MCP](https://github.com/Vizioz/Swagger-MCP). Klients izmanto dažus rīkus visām veidlapām. Kad vajadzīga konkrēta veidlapa, serveris noskaidro laukus un datu tipus izmantojot Swagger.

```mermaid
sequenceDiagram
    participant K as MCP klients
    participant S as vid-eds-mcp
    participant V as VID EDS
    K->>S: Atrodi veidlapu
    opt Katalogs vēl nav ielādēts
        S->>V: Pieprasa publisko Swagger aprakstu
        V-->>S: Darbības un datu struktūras
        S->>S: Izveido katalogu procesa atmiņā
    end
    S-->>K: Veidlapas lauki un pieejamās darbības
    K->>S: Pārbaudi melnraksta datus
    S-->>K: Priekšskatījums un brīdinājumi
    opt Izveide ir ieslēgta un klients apstiprina darbību
        K->>S: Izveido melnrakstu
        S->>V: Nosūta pārbaudītos datus ar EDS talonu
        V-->>S: Dokumenta ID
        S-->>K: Dokumenta ID
    end
```

[Swagger lasītājs](src/swagger/mod.rs) ielādē dokumentu vienreiz katrā servera procesā. [Shēmu veidotājs](src/swagger/schema.rs) seko vietējām `$ref` atsaucēm, lai noteiktu lauku struktūru. Veidlapas izpētei un melnraksta priekšskatījumam pietiek ar publisko aprakstu.

VID izmanto amizanti daudz `GET`endpoints (pat dokumentu pārbaudei u.c.). [Serveris atsevišķi nosaka](src/eds/routes.rs), pieejamās darbības un to definējumus.

## VID EDS API un MCP iespējas

| Ko piedāvā VID | Ko vari darīt MCP klientā |
| --- | --- |
| Veidlapas un to versijas | Atrast vajadzīgo versiju, noskaidrot obligātos laukus un pārbaudīt ievadi bez EDS talona. |
| Pārskati un reģistri | Pārbaudīt budžeta maksājumu stāvokli, skatīt maksājumu darījumus, darbinieku darba periodus, struktūrvienības un amatpersonas. |
| Dokumenti un pielikumi | Atlasīt dokumentus, pārbaudīt statusu, lasīt saturu un lejupielādēt izvēlētu pielikumu. |
| Melnraksti un pārbaude | Izveidot melnrakstu EDS un atsevišķi pieprasīt VID pārbaudi. Katru iespēju ieslēdz atsevišķi. |
| Dzēšana | Pēc atsevišķas atļaujas dzēst dokumentu, ja VID atgriež `VarDzest: true`. Tas var attiekties arī uz dokumentiem, kas nav melnraksti. |
| Iesniegšana un piekļuves talonu pārvaldība | Šīs darbības veic pats EDS. MCP serveris tās neizpilda. |

[VID publiskajā katalogā](https://eds.vid.gov.lv/api/help/docs/default) 2026. gada 26. decembrī bija 167 darbības. No tām 148 bija paredzētas 74 veidlapu versiju lasīšanai un melnrakstu izveidei. Pieejamie dati ir atkarīgi no tavām EDS tiesībām.

## Lietošanas piemēri (Will be finalised)

Neesmu spējis plaši iztestēt funkcijas, taču API darbību piedāvājums ir plašs, kā arī pats MCP nosedz visu pieejamo funkcionalitāti. Pielietojums viennozīmīgi atšķiries starp privātām un juridiskām personām, bet iesaku iztestēt savas ieceres (un reģistrēt problēmu, ja kkas neiet [šeit](https://github.com/AVilums/vid-eds-mcp/issues).

Zemāk ir daži piemēri, kuros to var pielietot kā privātpersona.  
  
### Nodokļu optimizācija
To be continued...

### Dokumentu/Ziņu paskaidrošana
To be continued...
  
### Atrodi deklarāciju un tās pielikumus

> Atrodi manas pēdējās piecas deklarācijas. Parādi dokumenta ID, nosaukumu un statusu. Kad izvēlēšos dokumentu, apkopo tā saturu un uzskaiti pielikumus. Pirms jebkura faila lejupielādes pajautā man.

### Deklarāciju sagatavošana
 To be continued...


## Deployment

Izvēlies **stdio**, ja MCP klients var pats palaist programmu tavā datorā, piem. CLI vai desktop applikācijas. Ja klientam vajadzīga HTTP adrese, palaid serveri ar **Docker Compose**.

Abos gadījumos sagatavo projektu un privātu konfigurācijas failu ārpus tā. Linux un macOS vari izmantot šādas komandas.

```sh
git clone https://github.com/AVilums/vid-eds-mcp.git
cd vid-eds-mcp
mkdir -p "$HOME/.config/vid-eds-mcp"
touch "$HOME/.config/vid-eds-mcp/eds.env"
chmod 600 "$HOME/.config/vid-eds-mcp/eds.env"
```

Lai piekļūtu saviem datiem, failā `eds.env` iestati `VID_EDS_KEY` vērtību atbilstoši [paraugam](.env.example). Izmanto [EDS piekļuves talonu](https://www.vid.gov.lv/lv/eds-api-servisa-apraksts) bez prefiksa `Bearer`. Talonu glabā tikai serverī.

### stdio

Ar stabilo Rust rīku komplektu kompilē programmu projekta mapē.

```sh
cargo build --locked --profile dist
```

Klienta konfigurācijā norādi abus pilnos ceļus. Klients pats palaidīs serveri, neatverot tīkla portu. Publisko katalogu vari izpētīt arī ar tukšu `eds.env`, ja klienta vidē nav iestatīti `VID_EDS_*` mainīgie.

```json
{
  "mcpServers": {
    "vid-eds": {
      "command": "/home/anna/vid-eds-mcp/target/dist/vid-eds-mcp",
      "args": ["--env-file", "/home/anna/.config/vid-eds-mcp/eds.env"]
    }
  }
}
```

### Docker Compose

Papildus `VID_EDS_KEY` failā `eds.env` iestati `VID_EDS_ACCESS_KEY`. Tā ir atsevišķa MCP klienta piekļuves atslēga. Ģenerē to ar `openssl rand -hex 32` un palaid serveri no projekta mapes.

```sh
docker compose --env-file "$HOME/.config/vid-eds-mcp/eds.env" up --build -d
```

Klientā norādi `http://127.0.0.1:8081/mcp` un autentifikācijai izmanto `VID_EDS_ACCESS_KEY` kā Bearer atslēgu. [Compose konfigurācija](compose.yml) ļauj pieslēgties tikai no šī datora. **Visi klienti ar šo atslēgu izmanto vienu EDS identitāti un tās tiesības.**

> [!CAUTION]
> Pēc noklusējuma serveris ļauj lasīt datus un sagatavot priekšskatījumus. Lai veidotu melnrakstus vai pieprasītu VID pārbaudi, failā `eds.env` iestati attiecīgi `VID_EDS_ENABLE_DRAFTS=true` vai `VID_EDS_ENABLE_VALIDATION=true`. Pēc izmaiņām pārstartē stdio klientu vai atkārto Compose komandu. Katru `execute_action` izsaukumu apstiprini pats.
>
> Compose konfigurācijā dzēšana ir izslēgta. Ja stdio režīmā ieslēdz `VID_EDS_ENABLE_DELETION=true`, vari dzēst jebkuru dokumentu, kuram VID atgriež `VarDzest: true`, arī tad, ja tas vairs nav melnraksts.

---

mcp-name: io.github.AVilums/vid-eds-mcp
[GNU GPL v2 licence](LICENSE) · [Pirmkods](src) · [Testi](tests) · [Ziņot par problēmu](https://github.com/AVilums/vid-eds-mcp/issues) — pirms publicēšanas izņem piekļuves datus un nodokļu maksātāju informāciju.
