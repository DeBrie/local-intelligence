"""Small synthetic regression for localized form labels with presentation markup."""
import argparse
import json
import subprocess
from pathlib import Path

# Avoid plausible contact details. Score complete masking, not a partial
# detector hit. Each negative is a separate, entirely public field.
CASES = [
    ("- **Pre\u0301nom**: ", "Titre du cours"),
    ("• **Nu\u0301mero de estudiante:** ", "Nombre del curso"),
    ("**Vorname** = ", "Name der Ausstellung"),
    ("* Codice fiscale: ", "Titolo della mostra"),
    ("- Contato de emergência: ", "Nome da turma"),
    ("• Номер полиса: ", "Название курса"),
    ("**学生番号**：", "授業名"),
    ("- **会员编号：** ", "活动名称"),
    ("• 학번＝", "과목명"),
    ("- **رقم العضوية**: ", "اسم الدورة"),
    ("• छात्र संख्या: ", "पाठ्यक्रम"),
    ("**Numéro d'adhérent** : ", "Nom du produit"),
]


def run(binary, root, threshold):
    requests = []
    for label, public in CASES:
        for text in [label + "cobalt iris", f"- **{public}**: cobalt iris"]:
            requests.append(dict(op="pii.redact", modelRoot=str(root), text=text,
                                 piiProtection="enhanced", minConfidence=threshold))
    data = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in requests)
    output = subprocess.run([binary], text=True, input=data, stdout=subprocess.PIPE, check=True)
    results = [json.loads(line)["redactedText"] for line in output.stdout.splitlines()]
    if len(results) != len(requests):
        raise ValueError("Incomplete result set")
    return {
        "pairs": len(CASES),
        "private_fully_masked": sum(
            text.endswith("[REDACTED]") and "cobalt" not in text and "iris" not in text
            for text in results[::2]
        ),
        "public_unchanged": sum(
            text == req["text"] for text, req in zip(results[1::2], requests[1::2])
        ),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("root", type=Path)
    args = parser.parse_args()
    for threshold in [0.5, 1.0]:
        print(threshold, json.dumps(run(args.binary, args.root, threshold)))
