# Mesin online: Google via Chrome

Pilihan "Chrome (online)" di panel, default sejak Desember 2026, memakai Web Speech API milik Google Chrome. Chrome mendengarkan mikrofon dan mengirim suara ke layanan Google; hasilnya dikirim balik ke OpenKinetic dan tampil di overlay dan OBS seperti mesin lain.

| | Mesin lokal (Whisper) | Google via Chrome |
|---|---|---|
| Audio keluar dari perangkat | Tidak | **Ya, ke Google** |
| Butuh internet | Tidak | Ya |
| Biaya | Gratis | Gratis, tanpa API key |
| Pilihan mikrofon | Di panel OpenKinetic | Di Chrome (`chrome://settings/content/microphone`) |
| Default | Tidak, pilih di panel atau set `engine` / `--engine whisper` | **Ya** |

## Cara pakai

1. Di panel, pilih **Mesin pengenal ucapan: Google via Chrome (online)**, lalu **Mulai**.
2. Chrome membuka halaman `http://127.0.0.1:<port>/speech.html?token=...`. Izinkan mikrofon bila diminta.
3. Biarkan tab itu terbuka. Jika tertutup, klik **Buka di Chrome** di panel.

macOS juga harus mengizinkan Chrome memakai mikrofon: System Settings > Privacy & Security > Microphone > Google Chrome. Tanpa izin itu Chrome hanya mendengar hening dan melaporkan "no-speech".

## Keamanan

- Halaman hanya diterima dengan token acak yang berlaku untuk satu sesi, dan dengan `Origin` dari server lokal sendiri.
- Kode OpenKinetic tidak membuat koneksi keluar. Hanya Chrome yang menghubungi Google.
- Teks yang diterima tidak dicatat ke log.

## Batasan

- Web Speech API di Chrome tidak punya jaminan resmi dari Google untuk pemakaian seperti ini dan dapat berubah atau dibatasi.
- Hanya Google Chrome (dan Edge berbasis Chromium) yang didukung. Brave dan Firefox tidak punya layanan ini.
- Chrome berhenti mendengarkan setelah hening atau sekitar satu menit; halaman memulainya lagi otomatis.
- Timestamp kata tidak tersedia dari Chrome, jadi waktu kata dibagi rata (`Approximate`).
