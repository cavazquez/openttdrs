import io
import struct
import unittest
import wave

from extract_opensfx import samples


class SoundTests(unittest.TestCase):
    @staticmethod
    def catalogue():
        offsets = bytearray()
        entries = bytearray()
        original = []
        for i in range(73):
            wav = io.BytesIO()
            with wave.open(wav, "wb") as output:
                output.setparams((1, 2, 44100, 0, "NONE", ""))
                output.writeframes(struct.pack("<h", i))
            data = bytearray(wav.getvalue() + b"LIST\x04\0\0\0INFO")
            struct.pack_into("<I", data, 4, len(data) - 8)
            offsets.extend(
                struct.pack("<II", 0x80000000 | (73 * 8 + len(entries)), len(data))
            )
            entries.extend(b"\x04test" + data)
            original.append(bytes(data))
        return bytes(offsets + entries), original

    def test_preserves_pcm_length_and_trailing_metadata(self):
        cat, raw = self.catalogue()
        self.assertEqual(samples(cat), raw)
        with wave.open(io.BytesIO(samples(cat)[1])) as wav:
            self.assertEqual(wav.getnframes(), 1)
            self.assertEqual(wav.readframes(32), b"\x01\0")

    def test_invalid_catalogue_fails_before_writing(self):
        cat, _ = self.catalogue()
        for broken in (cat[:8], cat[:-1], cat[:8] + b"\xff" * 4 + cat[12:]):
            with self.assertRaises(ValueError):
                samples(broken)


if __name__ == "__main__":
    unittest.main()
