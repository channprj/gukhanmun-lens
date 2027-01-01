"""Measure the two engines the lens depends on: the gukhanmun binary and the OCR models.

    python3 -m venv .venv && .venv/bin/pip install onnxruntime numpy pillow opencv-python-headless
    .venv/bin/python experiments/bench.py text
    .venv/bin/python experiments/bench.py ocr --rec int8 --threads 2

macOS on Apple silicon only: it uses the system Korean fonts and the aarch64-apple-darwin binary.
Assets are downloaded once into .cache/ and checked against the hashes below.
Run each OCR configuration in its own process, because peak memory is per process.
"""

import argparse, hashlib, json, os, re, resource, select, statistics, subprocess, tarfile, time, unicodedata, urllib.request
from pathlib import Path

CACHE = Path(__file__).resolve().parent.parent / ".cache"
GITHUB = "https://github.com/dahlia/gukhanmun/releases/download/0.3.2/"
HF = "https://huggingface.co/"
QOTA = HF + "atonlee/Qota-OCR/resolve/b3e644a61b307b55d82839016576cbee03670d58/"
DET = HF + "PaddlePaddle/PP-OCRv6_tiny_det_onnx/resolve/2ba1506c0380b8f0b03dd142459aac66d4421f6c/"
ASSETS = {
    "gukhanmun.tar.bz2": (GITHUB + "gukhanmun-0.3.2-aarch64-apple-darwin.tar.bz2",
                          "e7b26d1adf9d48cf6d73b74e2f84d3716c26bded19fcf21e8a21ee71db4f52fd"),
    "det.onnx": (DET + "inference.onnx", "193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8"),
    "fp32.onnx": (QOTA + "onnx/model.onnx", "27ccd15d20a753652273a49e36b75530477687738dd503edce5f4e2b819a4d36"),
    "int8.onnx": (QOTA + "onnx/model_int8.onnx", "60f566fd5278cef46f22d8a732926f790dae66f6748b2342b28403dfb6a1b38a"),
    "charset.json": (QOTA + "preprocessor_config.json",
                     "fffcd60e1d556f2529efeb026797bbea269951c0f633812852c2aa33aa42e460"),
}
SAMPLE = "https://raw.githubusercontent.com/dahlia/gukhanmun/0.3.2/README.ko-Kore.md"
# Without the two "off" flags the binary holds all output until stdin closes.
RESIDENT = ["--disambiguation", "off", "--first-occurrence", "off"]
HANJA = "\u3400-\u9fff\uf900-\ufaff"
FONTS = {"gothic": "/System/Library/Fonts/AppleSDGothicNeo.ttc",
         "myungjo": "/System/Library/Fonts/Supplemental/AppleMyungjo.ttf"}


def asset(name):
    url, want = ASSETS[name]
    path = CACHE / name
    if not path.exists():
        CACHE.mkdir(exist_ok=True)
        with urllib.request.urlopen(url, timeout=60) as r:
            path.write_bytes(r.read())
    got = hashlib.sha256(path.read_bytes()).hexdigest()
    if got != want:
        raise SystemExit(f"{name}: sha256 {got}, expected {want}")
    return path


def binary():
    path = CACHE / "gukhanmun"
    archive = asset("gukhanmun.tar.bz2")
    if not path.exists():
        with tarfile.open(archive) as t:
            member = next(m for m in t.getmembers() if Path(m.name).name == "gukhanmun")
            path.write_bytes(t.extractfile(member).read())
        path.chmod(0o755)
    return str(path)


def peak_mib():
    return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 2**20


def now_mib():
    return int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(os.getpid())])) / 1024


def bench_text(_):
    lines = ["國漢文混用으로 쓴 大韓民國의 歷史를 읽는다.", "政府는 來日 經濟政策을 發表한다.",
             "女子와 男女, 音樂과 樂園, 不動産 法律", "六月에 金氏가 東市를 지났다."]
    args = [binary(), *RESIDENT, "--format", "text/html", "--rendering", "ruby-on-hanja",
            "--numerals", "hangul-phonetic", "--no-collapse-parens", "--no-loanwords", "--segmentation", "eager",
            "--dictionary", CACHE.parent / "crates/lens-gukhanmun/readings.gukfst"]
    spawn = []
    for _ in range(20):
        t = time.perf_counter()
        subprocess.run(args, input=lines[0].encode() + b"\n", capture_output=True, check=True)
        spawn.append((time.perf_counter() - t) * 1e3)
    print(f"one process per line: median {statistics.median(spawn):.1f} ms, max {max(spawn):.1f} ms, n=20")

    p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)

    def ask(line):
        t = time.perf_counter()
        p.stdin.write(line.encode() + b"\n")
        out = b""
        while not out.endswith(b"\n"):
            if not select.select([p.stdout], [], [], 2)[0]:
                raise SystemExit("no complete line within 2 s")
            out += p.stdout.read(65536)
        return (time.perf_counter() - t) * 1e3, out.decode().rstrip()

    def ps(field):
        return subprocess.check_output(["ps", "-o", field + "=", "-p", str(p.pid)], text=True).strip()

    for line in lines:
        print(" ", re.sub(r"<rp>.*?</rp>", "", ask(line)[1]))
    for run in range(3):
        ms = sorted(ask(lines[i % 4] + str(i))[0] for i in range(3000))
        print(f"resident run {run}: p50 {ms[1500]:.2f} ms, p99 {ms[2970]:.2f} ms, max {ms[-1]:.2f} ms, n=3000")
    before = ps("time")
    time.sleep(5)
    print(f"resident memory {int(ps('rss')) / 1024:.1f} MiB, cpu time {before} -> {ps('time')} over 5 s idle")
    p.stdin.close()
    print("exit code after stdin closes:", p.wait(5))


def sample_lines(width=38, count=24):
    path = CACHE / "sample.md"
    if not path.exists():
        with urllib.request.urlopen(SAMPLE, timeout=60) as r:
            path.write_bytes(r.read())
    text = re.sub(r"(?s)~~~~.*?~~~~", "", path.read_text("utf8"))
    lines = []
    for para in text.split("\n\n"):
        para = re.sub(r"\s+", " ", para).strip()
        if re.search(r"[|<]|^\[|={4}|-{4}", para):
            continue
        para = re.sub(r"\[([^\]]*)\](\[[^\]]*\]|\([^)]*\))?|[`*_\\]", r"\1", para)
        if len(re.findall(f"[{HANJA}]", para)) <= 15:
            continue
        line = ""
        for word in para.split(" "):
            if line and len(line) + len(word) + 1 > width:
                lines.append(line)
                line = word
            else:
                line = f"{line} {word}".strip()
        lines.append(line)
    if len(lines) < count:
        raise SystemExit(f"only {len(lines)} sample lines")
    return lines[:count]


def squash(s):
    return re.sub(r"\s", "", unicodedata.normalize("NFKC", s))


def distance(a, b):
    row = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        new = [i]
        for j, y in enumerate(b, 1):
            new.append(min(row[j] + 1, new[-1] + 1, row[j - 1] + (x != y)))
        row = new
    return row[-1]


def bench_ocr(opt):
    import cv2
    import numpy as np
    import onnxruntime as ort
    from PIL import Image, ImageDraw, ImageFont

    so = ort.SessionOptions()
    so.intra_op_num_threads = opt.threads
    so.enable_cpu_mem_arena = False
    so.enable_mem_pattern = False
    so.log_severity_level = 3
    providers = (["CoreMLExecutionProvider"] if opt.coreml else []) + ["CPUExecutionProvider"]
    memory = [("imports", now_mib())]
    det = ort.InferenceSession(asset("det.onnx"), so, providers=["CPUExecutionProvider"])
    memory.append(("detector", now_mib()))
    rec = ort.InferenceSession(asset(opt.rec + ".onnx"), so, providers=providers)
    memory.append(("recognizer", now_mib()))
    charset = json.loads(asset("charset.json").read_text("utf8"))["character_list"]
    lines = sample_lines()

    def page(font, px, dark):
        f = ImageFont.truetype(FONTS[font], px)
        step = int(px * 1.7)
        bg, fg = ((30, 30, 32), (230, 230, 230)) if dark else ((255, 255, 255), (20, 20, 20))
        im = Image.new("RGB", (px * 40, step * len(lines) + 40), bg)
        draw = ImageDraw.Draw(im)
        for i, line in enumerate(lines):
            draw.text((20, 20 + i * step), line, font=f, fill=fg)
        return np.array(im)[:, :, ::-1].copy()

    def detect(im):
        h, w = im.shape[:2]
        H, W = round(h / 32) * 32, round(w / 32) * 32
        x = cv2.resize(im, (W, H)).astype(np.float32) / 255
        x = (x - np.float32([0.485, 0.456, 0.406])) / np.float32([0.229, 0.224, 0.225])
        prob = det.run(None, {det.get_inputs()[0].name: x.transpose(2, 0, 1)[None]})[0][0, 0]
        stats = cv2.connectedComponentsWithStats((prob > 0.2).astype(np.uint8))[2]
        boxes = []
        for bx, by, bw, bh, _ in stats[1:]:
            if min(bw, bh) < 4 or prob[by:by + bh, bx:bx + bw].max() < 0.45:
                continue
            grow = bw * bh * 1.4 / (2 * (bw + bh))
            boxes.append((max(0, int((by - grow) * h / H)), min(h, int((by + bh + grow) * h / H)),
                          max(0, int((bx - grow) * w / W)), min(w, int((bx + bw + grow) * w / W))))
        return sorted(boxes)

    def read(crop):
        w = min(3200, max(1, round(crop.shape[1] * 48 / crop.shape[0])))
        x = np.zeros((1, 3, 48, max(320, w)), np.float32)
        x[0, :, :, :w] = (cv2.resize(crop, (w, 48)).astype(np.float32) / 127.5 - 1).transpose(2, 0, 1)
        best = rec.run(None, {rec.get_inputs()[0].name: x})[0][0].argmax(-1)
        return "".join(charset[k] for k, prev in zip(best, [0, *best[:-1]]) if k and k != prev)

    def to_hangul(text):
        return squash(subprocess.run([binary()], input=text, capture_output=True, text=True, check=True).stdout)

    truth = "\n".join(lines)
    gaps = lambda s: len(re.findall(f"[{HANJA}] (?=[{HANJA}])", s))
    hanja = len(re.findall(f"[{HANJA}]", truth))
    print(f"{opt.rec}, {opt.threads} threads{', coreml' if opt.coreml else ''}: "
          f"{len(lines)} lines, {len(squash(truth))} characters, {hanja} hanja")
    for name, font, px, dark, half in [("2x gothic", "gothic", 28, False, False), ("1x gothic", "gothic", 28, False, True),
                                       ("1x gothic dark", "gothic", 28, True, True), ("1x myungjo", "myungjo", 28, False, True)]:
        im = page(font, px, dark)
        if half:
            im = cv2.resize(im, None, fx=0.5, fy=0.5, interpolation=cv2.INTER_AREA)
        [read(im[a:b, c:d]) for a, b, c, d in detect(im)[:3]]
        t = time.perf_counter()
        boxes = detect(im)
        t_det = (time.perf_counter() - t) * 1e3
        cpu, t = time.process_time(), time.perf_counter()
        text = "\n".join(read(im[a:b, c:d]) for a, b, c, d in boxes)
        t_rec, cpu = (time.perf_counter() - t) * 1e3, (time.process_time() - cpu) * 1e3
        want, got = to_hangul(truth), to_hangul(text)
        print(f"  {name:<15} OCR error {100 * distance(squash(truth), squash(text)) / len(squash(truth)):.1f}%, "
              f"hangul error {100 * distance(want, got) / len(want):.1f}%, split hanja {gaps(text) - gaps(truth)}, "
              f"detect {t_det:.0f} ms, read {t_rec / len(boxes):.0f} ms/line, cpu {cpu / len(boxes):.0f} ms/line, "
              f"page {t_det + t_rec:.0f} ms")
        memory.append((name, now_mib()))
    print("  memory after each step, MiB: " + ", ".join(f"{k} {v:.0f}" for k, v in memory) + f"; peak {peak_mib():.0f}")


parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
sub = parser.add_subparsers(required=True)
sub.add_parser("text").set_defaults(run=bench_text)
ocr = sub.add_parser("ocr")
ocr.add_argument("--rec", choices=["fp32", "int8"], default="int8")
ocr.add_argument("--threads", type=int, default=2)
ocr.add_argument("--coreml", action="store_true")
ocr.set_defaults(run=bench_ocr)
opt = parser.parse_args()
opt.run(opt)
