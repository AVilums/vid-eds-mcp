use serde_json::{Map, Value};

pub(super) fn report(model: &str, row: &mut Map<String, Value>) -> Option<()> {
    let (required, optional) = for_model(model)?;
    row.retain(|key, _| {
        required
            .split_ascii_whitespace()
            .chain(optional.split_ascii_whitespace())
            .any(|name| name == key)
    });
    required
        .split_ascii_whitespace()
        .all(|key| row.get(key).is_some_and(|v| !v.is_null()))
        .then_some(())
}

// Keep business fields such as VAT numbers. A generic name like Kods is
// a personal code only on specific rows, not throughout the catalog.
pub(super) fn form(model: &str, row: &mut Map<String, Value>) -> Option<()> {
    match model {
        "MNv4.R3" | "MNv5.R3" | "MNv6.R3" => row.remove("Kods"),
        "AIISv1.R" => row.remove("SamKods"),
        "ZSLv1.Row" => row.remove("NsKods"),
        "HKSv1.Row" => row.remove("CitsPersonasRegNumurs"),
        "DAC7v1.TinCode" => row.remove("TinCode"),
        _ => None,
    };
    row.retain(|key, _| {
        !matches!(key.as_str(), "UID" | "Saturs" | "FileContent")
            && !["PersonasKods", "PersKods", "NmrKods", "NMRKods"]
                .iter()
                .any(|suffix| key.ends_with(suffix))
    });
    Some(())
}

// Reviewed required and optional output keys. An upstream schema change cannot
// silently expose personal codes, even in nested tax-book rows.
fn for_model(model: &str) -> Option<(&'static str, &'static str)> {
    const DOC: (&str, &str) = (
        "Id DokumentaVeids Izveidots StatussId Statuss IrBridinajumi",
        "Iesniegts DokumentaVersija PeriodsNo PeriodsLidz Papildinformacija VarIesniegt VarDzest IrSanemtasAtbildes Arhivets",
    );
    Some(match model {
        "Documents.DokumentuSarakstaIeraksts" => DOC,
        "Documents.Dokuments" => (
            DOC.0,
            "Iesniegts DokumentaVersija PeriodsNo PeriodsLidz Papildinformacija VarIesniegt VarDzest IrSanemtasAtbildes Arhivets ParbaudesRezultats SanemtasAtbildes",
        ),
        "Global.MessageModel" => ("", "Kluda Bridinajums Informacija Apstiprinajums"),
        "DocumentsList.ReceivedAnswer" => ("", "Tips Datums Teksts"),
        "KeyValuePair_Int32_String" | "KeyValuePair_String_String" => ("Key Value", ""),
        "Departments.Department" => (
            "Nosaukums RegNr Veids",
            "Datums VeidsTeksts Adrese AdresesSaistiba AdresesSaistibaTeksts",
        ),
        "Officials.Official" => (
            "VardsUzvards AmataKods AmataNosaukums DatumsNo",
            "DatumsLidz Ierednis Aizvieto",
        ),
        "Reports.Dependents.Result" => ("Apgadajamie", ""),
        "Reports.Dependents.Apgadajamais" => ("", "Vards Uzvards DatumsNo DatumsLidz"),
        "Reports.EmployeesWorkPeriods.Result" => (
            "Darbinieki",
            "PieprasijumaIzpildesLaiks StavoklisUz RegistracijasNumurs Nosaukums",
        ),
        "Reports.EmployeesWorkPeriods.EmployeeResult" => ("", "Darbinieks PeriodsNo PeriodsLidz"),
        "Reports.CertificatesOfResidency.Result" => ("RezidentaApliecibas", ""),
        "Reports.CertificatesOfResidency.RezidentaAplieciba" => (
            "",
            "Nosaukums IenakumuVeids RezidencesValsts DatumsNo DatumsLidz",
        ),
        "Reports.Taxbooks.Result" => ("Gramatinas", ""),
        "Reports.Taxbooks.Gramatina" => (
            "VardsUzvards Numurs IzdosanasDatums DatumsNo IzmainuDatums",
            "DatumsLidz Apgadajamie Pensijas PapilduAtvieglojumi IinLikmes PrognozetaisMinimums",
        ),
        "Reports.Taxbooks.Apgadajamais"
        | "Reports.Taxbooks.Pensija"
        | "Reports.Taxbooks.PapilduAtvieglojums"
        | "Reports.Taxbooks.IinLikme"
        | "Reports.Taxbooks.PrognozetaisMinimums" => (
            "Veids DatumsNo IerakstaDatums",
            "DatumsLidz VardsUzvards Summa",
        ),
        "Reports.BudgetPaymentStatus.Result" => (
            "ParadsParmaksa",
            "NakotnesMaksajumi Nodokli NodokliKopa Saistibas SummaNeattiecinata",
        ),
        "Reports.BudgetPaymentStatus.Nodoklis" => (
            "",
            "Veids ParadsParmaksa Pamatsumma NokavejumaNauda SodaNauda SummaNeattiecinata",
        ),
        "Reports.BudgetPaymentStatus.Saistiba" => (
            "",
            "Veids Dokuments PeriodsNo PeriodsLidz AprekinataSumma ParadsParmaksa RaditMuitasPazinojumu",
        ),
        "Reports.PaymentTransactions.Result" => ("Transakcijas", ""),
        "Reports.PaymentTransactions.Transakcija" => (
            "Datums Summa",
            "SaistibasDokumentaNr Aprekins AprekinaPamatojums SaistibasVeids IenemumuVeids BudzetaKlasifikacijasKods SummasVeids MaksajumaUzdevumaNr SaistitaDokumentaNr Info PeriodsNo PeriodsLidz",
        ),
        "Reports.TaxiCarriages.Result" => ("Parvadajumi", ""),
        "Reports.TaxiCarriages.Parvadajums" => (
            "",
            "ParvadatajaRegNr TransportlidzeklaNr SakumaLaiks BeiguLaiks Attalums BrauksanasMaksa NorekinuVeids NorekinuVeidsTeksts SasijasNumurs AbsolutaSummatoraStavoklis Komisija Izveidots",
        ),
        _ => return None,
    })
}
