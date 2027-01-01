import unittest

from verify import CPU, METAL, check_slice


class SwiftPackageTests(unittest.TestCase):
    def test_device_requires_gguf_and_embedded_metal(self):
        check_slice(CPU | METAL, simulator=False)
        for symbol in CPU | METAL:
            with self.subTest(symbol=symbol), self.assertRaises(ValueError):
                check_slice((CPU | METAL) - {symbol}, simulator=False)

    def test_simulator_requires_cpu_gguf(self):
        check_slice(CPU, simulator=True)
        for symbols in [CPU | METAL, {"_li_execute"}]:
            with self.assertRaises(ValueError):
                check_slice(symbols, simulator=True)
