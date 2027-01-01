//! Additional localized labels for forms with one field per line.
//! Only match a complete label. Names of events, venues and documents
//! should not match a substring of a label for a person's name.
use std::{collections::HashMap, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

// Keep these aliases separate from patterns used in free text. Exact
// assignments also work for values without capitalization or ASCII digits.
const LABELS: &[(&str, &str)] = &[
    ("custom", "emergency contact|emergency contact name|emergency phone|emergency contact number|emergency telephone|contacto de emergencia|contact en cas d’urgence|contact d’urgence|notfallkontakt|contatto di emergenza|contato de emergência|緊急連絡先|紧急联系人|비상연락처"),
    ("person", "prénom|nom de famille|nom et prénom|nom de naissance|apellidos|nombre y apellidos|nombres y apellidos|sobrenome|nome e cognome|cognome|vorname|nachname|vollständiger name|familienname|volledige naam|achternaam"),
    ("person", "фио|отчество|полное имя|imię|nazwisko|imię i nazwisko|ad soyad|adı soyadı|ονοματεπώνυμο|họ và tên|nama lengkap|שם מלא|الاسم الثلاثي|पूरा नाम|नाम|ชื่อเต็ม|ชื่อ-นามสกุล|성명|이름|真实姓名|本名|フリガナ"),
    ("date_time", "data di nascita|data de nascimento|data urodzenia|doğum tarihi|ημερομηνία γέννησης|ngày sinh|tanggal lahir|geboortedatum|تاريخ الميلاد|تاريخ الولادة|תאריך לידה|जन्म तिथि|जन्मतिथि|जन्म की तारीख|วันเกิด|生年月日|出生日期|出生年月日|生日|생년월일"),
    ("address", "geburtsort|lieu de naissance|lugar de nacimiento|luogo di nascita|место рождения|anschrift|postanschrift|wohnanschrift|privatadresse|hausanschrift|adresse postale|adresse personnelle|adresse du domicile|domicilio|dirección postal|dirección particular|dirección de casa|endereço postal|endereço residencial|indirizzo postale|indirizzo di casa|indirizzo di residenza"),
    ("address", "домашний адрес|адрес проживания|adres zamieszkania|ev adresi|địa chỉ nhà|عنوان المنزل|عنوان السكن|כתובת מגורים|घर का पता|ที่อยู่บ้าน|住所|自宅住所|家庭住址|居住地址|住址|집 주소|자택 주소"),
    ("password", "contraseña de acceso|clave de acceso|senha de acesso|пароль для входа|hasło|şifre|parola|κωδικός πρόσβασης|mật khẩu|kata sandi|סיסמה|ססמה|كلمة السر|पासवर्ड|รหัสผ่าน|비밀번호|암호|暗証番号|登录密码|登入密碼|密碼|口令"),
    ("phone_number", "teléfono móvil|teléfono personal|número de teléfono|téléphone portable|numéro de téléphone|handynummer|mobilnummer|telefone celular|numero di telefono|cellulare|numer telefonu|номер телефона|мобильный телефон|cep telefonu|số điện thoại|رقم الهاتف|رقم الجوال|מספר טלפון|मोबाइल नंबर|फ़ोन नंबर|เบอร์โทรศัพท์|휴대전화|휴대폰 번호|전화번호|携帯電話|携帯電話番号|電話番号|手机号|手机号码|電話號碼"),
    ("custom", "library card number|membership card number|numéro étudiant|n° étudiant|numéro d’étudiant|matricule|numéro d’adhérent|número de estudiante|matrícula|número de matrícula|matrikelnummer|mitgliedsnummer|kundennummer|personalnummer|versichertennummer|codice socio|numero di matricola|codice fiscale|numero di tessera|número de associado"),
    ("custom", "номер студенческого билета|табельный номер|номер паспорта|номер полиса|номер участника|numer karty członkowskiej|numer albumu|numer klienta|pesel|üye numarası|öğrenci numarası|mã sinh viên|mã số sinh viên|mã khách hàng|מספר חבר|מספר זהות|رقم العضوية|رقم الطالب|الرقم الجامعي|رقم الهوية|رقم جواز السفر"),
    ("custom", "विद्यार्थी क्रमांक|छात्र संख्या|सदस्य संख्या|आधार संख्या|आधार नंबर|रोल नंबर|รหัสนักศึกษา|รหัสสมาชิก|학번|회원번호|회원 번호|사번|주민등록번호|会員番号|学生番号|学籍番号|社員番号|旅券番号|会员编号|会员号|會員編號|學號|学号|工号|证件号码|护照号码"),
    ("custom", "kan grubu|groupe sanguin|grupo sanguíneo|gruppo sanguigno|blutgruppe|grupa krwi|группа крови|فصيلة الدم|रक्त समूह|혈액형|血液型|血型"),
];

fn key(label: &str) -> String {
    // Normalize only the small label. Keep all byte offsets in the input.
    label
        .nfkc()
        .collect::<String>()
        .replace(['’', '‘', 'ʼ'], "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

static INDEX: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for &(kind, labels) in LABELS {
        for label in labels.split('|') {
            map.insert(key(label), kind);
        }
    }
    map
});

pub(super) fn scan(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    let mut base = 0;
    for line in text.split_inclusive(['\r', '\n']) {
        let end = base + line.trim_end().len();
        base += line.len();
        let Some((label, raw)) = line.split_once([':', '=', '：', '＝']) else {
            continue;
        };
        let value = raw.trim();
        if label.len() > 128 || value.is_empty() {
            continue;
        }
        let label = label.trim();
        let label = label
            .strip_prefix(['-', '*', '•'])
            .filter(|s| s.starts_with(char::is_whitespace))
            .unwrap_or(label)
            .trim_start();
        // Accept **label**: value and **label:** value. Never strip
        // arbitrary leading punctuation from a potentially private value.
        let (label, value) = match label.strip_prefix("**") {
            Some(inner) => {
                if let Some(name) = inner.strip_suffix("**") {
                    (name, value)
                } else if let Some(rest) = raw.strip_prefix("**") {
                    (inner, rest.trim())
                } else {
                    continue;
                }
            }
            None => (label, value),
        };
        if !value.is_empty() {
            if let Some(kind) = INDEX.get(&key(label)) {
                emit(end - value.len(), end, kind);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_labels_keep_exact_offsets_and_require_complete_headings() {
        let text = "🍃\n- **Pre\u{301}nom** :  Zoë  \r\n• **Numéro d'adhérent:**  X 9\n* 学生番号：文\n- **Nom du produit**: public\n**Vorname**: **Ada**\n**Nachname:**   ";
        let mut found = Vec::new();
        scan(text, |a, b, _| found.push(&text[a..b]));
        assert_eq!(found, ["Zoë", "X 9", "文", "**Ada**"]);
    }

    #[test]
    fn local_assignments_preserve_offsets_and_public_headings() {
        let text = "🪴 NOMBRE DEL CURSO: Patio\r\n  Vorname = aïda  \r血液型：Ａ型\nनाम＝नील\nNom de famille du personnage: Ada\n会員番号:   \nTitre: Lettre";
        let mut found = Vec::new();
        scan(text, |a, b, kind| found.push((kind, &text[a..b])));
        assert_eq!(
            found,
            [("person", "aïda"), ("custom", "Ａ型"), ("person", "नील")]
        );
    }

    #[test]
    fn every_localized_label_covers_the_complete_line_value() {
        for &(kind, aliases) in LABELS {
            for label in aliases.split('|') {
                let text = format!("  {label}  ：  X y.z!  \n");
                let mut found = Vec::new();
                scan(&text, |a, b, k| found.push((k, &text[a..b])));
                assert_eq!(found, [(kind, "X y.z!")], "{label}");
            }
        }
    }
}
