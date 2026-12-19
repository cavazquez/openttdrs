#!/usr/bin/env python3
"""Extract the 73 original RIFF files of OpenSFX without re-encoding PCM."""

import argparse
import io
from pathlib import Path
import struct
import wave


def samples(data: bytes) -> list[bytes]:
    # OpenSFX stores absolute offsets (top bit set) and lengths excluding
    # the Pascal string. Some WAVs contain a LIST chunk following the PCM.
    count = 73
    header_size = count * 8
    if (
        len(data) < header_size
        or struct.unpack_from("<I", data)[0] != header_size | 0x80000000
    ):
        raise ValueError("Expected an OpenSFX CAT with 73 named WAVs")
    result = []
    for index in range(count):
        raw, size = struct.unpack_from("<II", data, index * 8)
        start = raw & 0x7FFFFFFF
        if not raw & 0x80000000 or not header_size <= start < len(data):
            raise ValueError(f"Invalid CAT offset for slot {index}")
        start += data[start] + 1
        sample = data[start : start + size]
        if (
            len(sample) != size
            or len(sample) < 44
            or struct.unpack_from("<I", sample, 4)[0] + 8 != size
        ):
            raise ValueError(f"Truncated RIFF at slot {index}")
        with wave.open(io.BytesIO(sample)) as wav:
            frames = wav.getnframes()
            # Slots 34 and 50 are unused in OpenSFX 1.0.3 and have no PCM.
            if frames == 0 and index not in (34, 50):
                raise ValueError(f"Empty PCM at slot {index}")
            if (
                len(wav.readframes(frames))
                != frames * wav.getsampwidth() * wav.getnchannels()
            ):
                raise ValueError(f"Incomplete PCM at slot {index}")
        result.append(sample)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cat", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    files = samples(args.cat.read_bytes())
    args.output.mkdir(exist_ok=True, parents=True)
    for index, sample in enumerate(files):
        (args.output / f"osfx_{index:02}.wav").write_bytes(sample)


if __name__ == "__main__":
    main()
