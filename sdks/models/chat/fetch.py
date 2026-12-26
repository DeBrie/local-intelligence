"""Install the default chat package from the Local Intelligence CDN."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from cdn import DEFAULTS, install_model

ROOT = Path(__file__).resolve().parents[3] / "dist/parity/chat"


def fetch():
    install_model(DEFAULTS["chat"], ROOT)


if __name__ == "__main__":
    fetch()
