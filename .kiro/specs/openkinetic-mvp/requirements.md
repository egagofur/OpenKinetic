# Requirements Document

## Introduction

OpenKinetic adalah aplikasi desktop yang mengubah ucapan (system audio atau mikrofon) menjadi kinetic typography real-time: kata-kata muncul dan beranimasi di layar sesuai ritme ucapan. Dokumen ini berfungsi sebagai PRD sekaligus requirements untuk implementation plan (mengikuti konvensi skill writing-plans: Global Constraints, Review Focus, task kecil yang dapat diuji).

Catatan sumber: dokumen ini disusun dari keputusan tahap clarify. Brief produk lengkap dari pengguna tidak tersedia di workspace saat dokumen ini ditulis (workspace kosong), sehingga detail yang tidak tercantum di keputusan clarify ditandai sebagai asumsi pada bagian "Asumsi".

### Vision

Siapa pun yang berbicara (streamer, presenter, content creator) dapat menampilkan teks animasi yang hidup dari suaranya sendiri atau audio sistem, secara lokal, tanpa mengirim audio ke cloud.

### Use Cases

1. Streamer menampilkan caption kinetic di OBS lewat Browser Source saat berbicara ke mikrofon.
2. Presenter menampilkan caption kinetic dari audio sistem (misalnya video call atau video yang diputar) pada Floating Overlay di atas aplikasi lain.
3. Pengembang OpenKinetic membandingkan Whisper.cpp dan Sherpa-ONNX pada ucapan Bahasa Indonesia untuk memilih engine default.

### User Flow (PoC)

1. Pengguna memilih sumber audio (system audio atau mikrofon).
2. Pengguna memberi izin macOS yang diperlukan.
3. Pengguna memulai sesi; audio ditangkap, disegmentasi oleh VAD, ditranskripsi, dan dianimasikan.
4. Teks tampil di Floating Overlay dan/atau OBS Browser Source.
5. Pengguna menghentikan sesi; semua buffer audio dan transkrip dibuang.

### Prioritas

**P0 (wajib untuk PoC):** Audio Capture macOS (system audio + mic), Silero VAD, STT trait dengan dua backend, partial transcription reconciliation, Animation Engine, Floating Overlay minimal, OBS Browser Source, privacy defaults, benchmark Bahasa Indonesia.

**P1 (dikonfirmasi masuk spec ini, dikerjakan setelah P0 lulus):** pemilihan backend STT saat startup lewat file konfigurasi hanya-baca, pemilihan perangkat mikrofon, indikator level audio pada panel kontrol. P1 lain dari brief (OBS Virtual Camera workflow, terjemahan otomatis, deteksi multi-bahasa, export transcript, global shortcut, preset sharing) ditunda.

### Out of Scope (Out-of-PoC Roadmap)

Item berikut ditunda ke spec berikutnya dan dicatat sebagai roadmap:

- Full Desktop UI (jendela utama, pengaturan lengkap).
- Style playground (editor interaktif gaya animasi).
- Save configuration (penyimpanan preset dan konfigurasi pengguna).
- Windows dukungan (WASAPI) pada fase berikutnya.
- Linux: bukan target.
- Penyimpanan audio atau transkrip (tidak direncanakan; lihat Privacy).
- Terjemahan, diarization (pemisahan pembicara), dan bahasa selain Indonesia dan Inggris.

### Asumsi

- Bahasa target ucapan: Bahasa Indonesia, dengan istilah teknis bahasa Inggris dapat muncul di tengah kalimat.
- Versi macOS minimum: 13 (dikonfirmasi pengguna; ScreenCaptureKit untuk 13 sampai 14.1); Core Audio Process Taps memerlukan macOS 14.2 atau lebih baru.
- Bahasa implementasi inti: Rust; Animation Engine dan renderer di TypeScript (dikonfirmasi pengguna).
- UI memakai Tailwind CSS + shadcn/ui di atas token dua lapis (dikonfirmasi pengguna).
- Model STT disediakan lokal oleh pengguna mengikuti `docs/setup-models.md` (dikonfirmasi pengguna); PoC tidak membuat model downloader dan tidak memiliki kode jaringan.

## Glossary

- **OpenKinetic**: Aplikasi keseluruhan yang didefinisikan dokumen ini.
- **Audio_Capture**: Komponen yang menangkap audio dari system audio atau mikrofon.
- **System_Audio_Source**: Sumber audio keluaran sistem macOS, ditangkap melalui ScreenCaptureKit atau Core Audio Process Taps.
- **Mic_Source**: Sumber audio mikrofon, ditangkap melalui CPAL.
- **Audio_Frame**: Blok sampel PCM mono float32 pada 16 kHz hasil normalisasi.
- **VAD**: Voice Activity Detection menggunakan model Silero VAD.
- **Speech_Segment**: Rentang Audio_Frame berurutan yang ditandai VAD sebagai ucapan, dengan segment_id unik.
- **STT_Engine**: Trait Rust tunggal yang diimplementasikan oleh setiap backend speech-to-text.
- **Whisper_Backend**: Implementasi STT_Engine berbasis Whisper.cpp.
- **Sherpa_Backend**: Implementasi STT_Engine berbasis Sherpa-ONNX.
- **Hypothesis**: Hasil transkripsi sementara (partial) atau final untuk satu Speech_Segment, berisi daftar Token dan nomor revision.
- **Token**: Satu kata atau potongan teks dengan timestamp mulai dan selesai relatif terhadap awal Speech_Segment.
- **Reconciler**: Komponen yang menggabungkan urutan Hypothesis partial dan final menjadi aliran Word_Event yang stabil.
- **Word_Event**: Event keluaran Reconciler dengan tipe Add, Replace, atau Commit untuk satu kata.
- **Committed_Word**: Kata yang sudah final dan tidak boleh berubah atau hilang.
- **Tentative_Word**: Kata dari Hypothesis partial yang masih dapat direvisi.
- **Stable_Prefix**: Awalan Hypothesis yang identik pada sedikitnya N revision partial berturut-turut (N default 2).
- **Animation_Engine**: Komponen yang menerjemahkan Word_Event menjadi state animasi per kata (posisi, opacity, scale, waktu).
- **Render_Frame**: Snapshot state animasi yang dikirim ke renderer.
- **Floating_Overlay**: Jendela macOS transparan, selalu di atas, tanpa fokus, yang merender Render_Frame.
- **OBS_Browser_Source**: Halaman web lokal yang dilayani OpenKinetic dan dipakai sebagai Browser Source di OBS.
- **Local_Server**: Server HTTP dan WebSocket yang terikat ke 127.0.0.1.
- **Benchmark_Harness**: Alat command-line yang menjalankan kedua backend pada dataset audio uji dan melaporkan akurasi dan latency.
- **WER**: Word Error Rate.
- **CER**: Character Error Rate.
- **Engineering_Target**: Angka target performa yang belum diverifikasi; harus diberi label "belum terverifikasi" sampai diukur oleh Benchmark_Harness.

## Requirements

### Requirement 1: System Audio Capture

**User Story:** Sebagai streamer, saya ingin menangkap audio sistem macOS, sehingga ucapan dari aplikasi lain dapat dijadikan kinetic typography.

#### Acceptance Criteria

1. WHEN pengguna memulai sesi dengan System_Audio_Source dipilih, THE Audio_Capture SHALL mulai mengirim Audio_Frame dari audio keluaran sistem macOS.
2. WHERE macOS versi 14.2 atau lebih baru tersedia, THE Audio_Capture SHALL mendukung Core Audio Process Taps sebagai mekanisme System_Audio_Source.
3. WHERE macOS versi 13 sampai sebelum 14.2 digunakan, THE Audio_Capture SHALL menggunakan ScreenCaptureKit sebagai mekanisme System_Audio_Source.
4. IF izin Screen Recording atau Audio Capture belum diberikan, THEN THE Audio_Capture SHALL melaporkan error bertipe PermissionDenied yang menyebut nama izin yang kurang.
5. WHEN sesi dihentikan, THE Audio_Capture SHALL menghentikan stream dan melepaskan sumber daya sistem dalam 1 detik.

### Requirement 2: Microphone Capture

**User Story:** Sebagai streamer, saya ingin menangkap mikrofon, sehingga suara saya sendiri menjadi teks animasi.

#### Acceptance Criteria

1. WHEN pengguna memulai sesi dengan Mic_Source dipilih, THE Audio_Capture SHALL menangkap audio dari perangkat input default melalui CPAL.
2. IF izin Microphone belum diberikan, THEN THE Audio_Capture SHALL melaporkan error bertipe PermissionDenied yang menyebut izin Microphone.
3. IF perangkat input terputus selama sesi, THEN THE Audio_Capture SHALL melaporkan error DeviceLost dan menghentikan sesi tanpa crash.
4. IF tidak ada perangkat input tersedia saat sesi dimulai, THEN THE Audio_Capture SHALL melaporkan error NoInputDevice.

### Requirement 3: Audio Normalization

**User Story:** Sebagai developer, saya ingin semua sumber audio dinormalisasi ke satu format, sehingga VAD dan STT_Engine menerima input yang konsisten.

#### Acceptance Criteria

1. THE Audio_Capture SHALL mengeluarkan Audio_Frame mono float32 pada 16 kHz untuk setiap sumber, apa pun sample rate dan jumlah kanal perangkat asal.
2. WHEN sample rate perangkat berubah selama sesi, THE Audio_Capture SHALL menyesuaikan resampler dan melanjutkan keluaran pada 16 kHz tanpa menghentikan sesi.
3. WHILE konsumer downstream lebih lambat dari produsen, THE Audio_Capture SHALL menggunakan ring buffer berkapasitas terbatas dan membuang frame tertua ketika buffer penuh.
4. WHEN frame dibuang karena buffer penuh, THE Audio_Capture SHALL menambah penghitung dropped_frames yang dapat dibaca oleh Benchmark_Harness.
5. THE Audio_Capture SHALL melakukan pemrosesan callback audio tanpa alokasi memori dan tanpa lock yang dapat memblokir thread audio.

### Requirement 4: VAD Segmentation

**User Story:** Sebagai pengguna, saya ingin ucapan dipotong menjadi segmen yang rapi, sehingga STT hanya memproses suara bicara.

#### Acceptance Criteria

1. WHEN Audio_Frame diterima, THE VAD SHALL menjalankan Silero VAD dan menghasilkan probabilitas ucapan per jendela 32 ms.
2. WHEN probabilitas ucapan melewati ambang mulai (default 0,5) selama minimal 96 ms, THE VAD SHALL membuka Speech_Segment baru dengan segment_id unik.
3. WHEN probabilitas ucapan berada di bawah ambang akhir (default 0,35) selama minimal 500 ms, THE VAD SHALL menutup Speech_Segment.
4. WHILE Speech_Segment terbuka, THE VAD SHALL menutup segmen paksa ketika durasinya mencapai 30 detik dan membuka segmen baru tanpa kehilangan sampel.
5. THE VAD SHALL menyertakan padding 200 ms audio sebelum awal ucapan terdeteksi pada setiap Speech_Segment.
6. IF audio berisi hanya keheningan atau noise di bawah ambang, THEN THE VAD SHALL tidak menghasilkan Speech_Segment.

### Requirement 5: STT Engine Trait

**User Story:** Sebagai developer, saya ingin satu trait STT, sehingga backend dapat dibandingkan dan diganti tanpa mengubah komponen lain.

#### Acceptance Criteria

1. THE STT_Engine SHALL mendefinisikan operasi untuk memulai segmen, menerima Audio_Frame, menghasilkan Hypothesis partial, dan menghasilkan Hypothesis final per Speech_Segment.
2. THE STT_Engine SHALL menyertakan segment_id dan nomor revision yang naik monoton pada setiap Hypothesis.
3. THE STT_Engine SHALL menyertakan timestamp mulai dan selesai pada setiap Token.
4. WHEN backend dipilih pada konfigurasi startup, THE OpenKinetic SHALL membuat instance Whisper_Backend atau Sherpa_Backend melalui trait yang sama tanpa perubahan kode pada Reconciler atau Animation_Engine.
5. IF model backend tidak ditemukan atau gagal dimuat, THEN THE STT_Engine SHALL mengembalikan error ModelLoadFailed yang menyertakan path model.
6. IF inferensi gagal untuk suatu Speech_Segment, THEN THE STT_Engine SHALL mengembalikan error InferenceFailed untuk segment_id tersebut dan tetap menerima segmen berikutnya.

### Requirement 6: Whisper.cpp Backend

**User Story:** Sebagai pengguna, saya ingin transkripsi memakai Whisper.cpp, sehingga saya mendapat akurasi umum yang baik untuk Bahasa Indonesia.

#### Acceptance Criteria

1. THE Whisper_Backend SHALL mengimplementasikan STT_Engine menggunakan Whisper.cpp dengan bahasa diset ke Indonesia (id).
2. WHILE Speech_Segment terbuka, THE Whisper_Backend SHALL menghasilkan Hypothesis partial dengan menjalankan ulang inferensi pada audio terkumpul setiap interval yang dapat dikonfigurasi (default 500 ms).
3. WHEN Speech_Segment ditutup, THE Whisper_Backend SHALL menghasilkan tepat satu Hypothesis final untuk segmen tersebut.
4. THE Whisper_Backend SHALL menghasilkan timestamp tingkat kata pada setiap Token.

### Requirement 7: Sherpa-ONNX Backend

**User Story:** Sebagai pengguna, saya ingin transkripsi memakai Sherpa-ONNX, sehingga saya dapat memakai engine streaming dengan latency rendah.

#### Acceptance Criteria

1. THE Sherpa_Backend SHALL mengimplementasikan STT_Engine menggunakan Sherpa-ONNX dengan model yang mendukung Bahasa Indonesia.
2. WHILE Speech_Segment terbuka, THE Sherpa_Backend SHALL menghasilkan Hypothesis partial secara inkremental saat Audio_Frame baru diterima.
3. WHEN Speech_Segment ditutup, THE Sherpa_Backend SHALL menghasilkan tepat satu Hypothesis final untuk segmen tersebut.
4. IF model Sherpa-ONNX yang dipilih tidak mendukung timestamp kata, THEN THE Sherpa_Backend SHALL mengisi timestamp Token dari timestamp tingkat token model dan menandai Hypothesis dengan timestamp_quality = Approximate.

### Requirement 8: Benchmark Bahasa Indonesia

**User Story:** Sebagai developer, saya ingin membandingkan kedua backend pada Bahasa Indonesia, sehingga saya dapat memilih engine default berdasarkan data.

#### Acceptance Criteria

1. WHEN Benchmark_Harness dijalankan dengan direktori dataset audio dan transkrip referensi, THE Benchmark_Harness SHALL menjalankan kedua backend pada dataset yang sama.
2. THE Benchmark_Harness SHALL melaporkan WER dan CER per backend setelah normalisasi teks (huruf kecil, tanda baca dihapus).
3. THE Benchmark_Harness SHALL melaporkan latency partial pertama, latency final setelah segmen ditutup, dan real-time factor per backend, masing-masing dengan nilai p50 dan p95.
4. THE Benchmark_Harness SHALL melaporkan jumlah revisi kata partial per segmen sebagai ukuran stabilitas.
5. THE Benchmark_Harness SHALL menyertakan sedikitnya satu subset dataset yang berisi istilah teknis bahasa Inggris dalam kalimat Indonesia.
6. THE Benchmark_Harness SHALL menulis hasil ke file JSON dan ringkasan tabel teks.
7. IF file referensi tidak ditemukan untuk suatu file audio, THEN THE Benchmark_Harness SHALL melewati file tersebut dan mencantumkannya pada laporan.

### Requirement 9: Partial Transcription Reconciliation

**User Story:** Sebagai pengguna, saya ingin teks tidak berkedip atau menghilang saat engine merevisi hasil sementara, sehingga animasi terasa stabil.

#### Acceptance Criteria

1. WHEN Reconciler menerima Hypothesis partial baru dengan revision lebih besar dari revision terakhir untuk segment_id yang sama, THE Reconciler SHALL membandingkan Token Hypothesis tersebut dengan Tentative_Word saat ini dan menghasilkan Word_Event hanya untuk perbedaan.
2. WHEN sebuah awalan Hypothesis identik pada N revision partial berturut-turut (N default 2), THE Reconciler SHALL menandai awalan tersebut sebagai Stable_Prefix dan tidak lagi mengubah kata di dalamnya pada revision partial berikutnya.
3. WHEN Hypothesis final diterima untuk suatu segment_id, THE Reconciler SHALL menghasilkan Word_Event Commit untuk setiap kata final dan menghasilkan Word_Event Replace hanya untuk Tentative_Word yang berbeda dari kata final pada posisi yang sama.
4. THE Reconciler SHALL tidak mengubah, menghapus, atau menggeser Committed_Word setelah Commit.
5. IF Hypothesis dengan revision lebih kecil atau sama dengan revision terakhir untuk segment_id yang sama diterima, THEN THE Reconciler SHALL membuangnya tanpa menghasilkan Word_Event.
6. IF Hypothesis untuk segment_id yang sudah memiliki Hypothesis final diterima, THEN THE Reconciler SHALL membuangnya tanpa menghasilkan Word_Event.
7. IF Hypothesis partial baru mengandung lebih sedikit Token daripada Tentative_Word saat ini, THEN THE Reconciler SHALL mempertahankan Tentative_Word yang tidak muncul dalam Hypothesis baru selama maksimal 2 revision sebelum menghapusnya.
8. WHEN dua Speech_Segment berurutan dihasilkan, THE Reconciler SHALL mengurutkan Word_Event berdasarkan urutan segment_id sehingga kata segmen sebelumnya selalu mendahului kata segmen berikutnya.
9. IF Hypothesis final dari segmen lebih lama tiba setelah Hypothesis partial segmen yang lebih baru, THEN THE Reconciler SHALL menempatkan kata final tersebut pada posisi segmennya tanpa mengubah Committed_Word segmen lain.
10. THE Reconciler SHALL menjadi fungsi deterministik: urutan Hypothesis masukan yang sama SHALL menghasilkan urutan Word_Event keluaran yang sama.

### Requirement 10: Animation Engine

**User Story:** Sebagai content creator, saya ingin kata muncul dengan animasi yang mengikuti ritme ucapan, sehingga hasilnya terasa seperti kinetic typography.

#### Acceptance Criteria

1. WHEN Word_Event Add diterima, THE Animation_Engine SHALL membuat state animasi untuk kata tersebut dengan animasi masuk (fade dan scale) selama 150 ms.
2. WHEN Word_Event Replace diterima, THE Animation_Engine SHALL menampilkan transisi crossfade dari kata lama ke kata baru selama 100 ms tanpa mengubah posisi kata lain.
3. WHEN Word_Event Commit diterima, THE Animation_Engine SHALL mengubah kata dari tampilan tentative (opacity 0,7) ke tampilan penuh (opacity 1,0).
4. WHILE kata berada di layar lebih lama dari durasi tampil (default 6 detik) setelah Commit, THE Animation_Engine SHALL menjalankan animasi keluar selama 300 ms lalu menghapus kata.
5. THE Animation_Engine SHALL menata kata dalam baris dengan word-wrap pada lebar yang dikonfigurasi dan menggulung baris lama ke atas saat tinggi melebihi area.
6. THE Animation_Engine SHALL menghasilkan Render_Frame pada 60 frame per detik selama ada animasi aktif.
7. THE Animation_Engine SHALL menerima waktu dari clock yang dapat disuntikkan sehingga animasi dapat diuji secara deterministik.
8. IF Word_Event merujuk kata yang tidak ada (Replace atau Commit tanpa Add), THEN THE Animation_Engine SHALL mencatat peringatan dan mengabaikan event tersebut.
9. IF Render_Frame berisi lebih dari 200 kata aktif, THEN THE Animation_Engine SHALL menghapus kata tertua yang sudah Committed_Word sampai jumlahnya tidak lebih dari 200.

### Requirement 11: Floating Overlay

**User Story:** Sebagai presenter, saya ingin overlay mengambang di atas aplikasi lain, sehingga saya dapat melihat hasil animasi tanpa membuka jendela lain.

#### Acceptance Criteria

1. WHEN sesi dimulai, THE Floating_Overlay SHALL menampilkan jendela transparan tanpa border yang selalu berada di atas jendela lain.
2. THE Floating_Overlay SHALL meneruskan klik mouse ke aplikasi di bawahnya sehingga tidak mengambil fokus.
3. WHEN Render_Frame diterima, THE Floating_Overlay SHALL merender kata sesuai posisi, opacity, dan skala pada Render_Frame.
4. WHEN sesi dihentikan, THE Floating_Overlay SHALL menyembunyikan jendela dan mengosongkan semua teks.
5. WHERE pengguna menjalankan aplikasi dengan flag --no-overlay, THE OpenKinetic SHALL berjalan tanpa Floating_Overlay.

### Requirement 12: OBS Browser Source

**User Story:** Sebagai streamer, saya ingin Browser Source untuk OBS, sehingga caption animasi dapat masuk ke scene stream saya.

#### Acceptance Criteria

1. WHEN sesi dimulai, THE Local_Server SHALL melayani halaman OBS_Browser_Source pada alamat http://127.0.0.1:{port}/ dengan port default 8787.
2. THE Local_Server SHALL mengikat hanya ke antarmuka loopback 127.0.0.1.
3. WHEN OBS_Browser_Source terhubung melalui WebSocket, THE Local_Server SHALL mengirim Render_Frame atau Word_Event dalam format JSON ber-versi.
4. THE OBS_Browser_Source SHALL merender latar belakang transparan sehingga cocok dengan Browser Source OBS.
5. WHEN klien WebSocket terhubung di tengah sesi, THE Local_Server SHALL mengirim snapshot kata aktif saat ini sebelum event berikutnya.
6. IF port yang dikonfigurasi sudah dipakai, THEN THE Local_Server SHALL melaporkan error PortInUse yang menyebut nomor port dan tidak memulai sesi.
7. IF klien WebSocket terputus, THEN THE Local_Server SHALL melepaskan koneksi tersebut tanpa mempengaruhi klien lain atau pipeline.

### Requirement 13: Privacy Defaults

**User Story:** Sebagai pengguna yang peduli privasi, saya ingin audio dan transkrip tidak disimpan, sehingga percakapan saya tidak meninggalkan jejak.

#### Acceptance Criteria

1. WHERE mesin lokal (Whisper_Backend atau Sherpa_Backend) dipilih, THE OpenKinetic SHALL memproses audio dan transkripsi seluruhnya di perangkat lokal tanpa mengirim audio atau teks ke jaringan eksternal. Mesin online (Requirement 18) adalah pengecualian yang harus dipilih pengguna secara eksplisit.
2. THE OpenKinetic SHALL menyimpan audio dan transkrip hanya di memori selama sesi.
3. WHEN sesi dihentikan, THE OpenKinetic SHALL membuang semua Audio_Frame, Speech_Segment, Hypothesis, dan kata aktif dari memori.
4. THE OpenKinetic SHALL tidak menulis isi audio atau teks ucapan ke log pada level log apa pun.
5. WHERE pengguna menjalankan Benchmark_Harness, THE Benchmark_Harness SHALL hanya membaca dataset dari direktori yang ditentukan pengguna dan tidak menyalin dataset.

### Requirement 14: Error Handling

**User Story:** Sebagai pengguna, saya ingin pesan kesalahan yang jelas dan sesi yang dapat dimulai ulang, sehingga masalah izin atau model mudah diperbaiki.

#### Acceptance Criteria

1. WHEN error pada komponen pipeline terjadi, THE OpenKinetic SHALL menampilkan pesan yang menyebut komponen penyebab dan tindakan perbaikan yang disarankan.
2. IF error fatal terjadi pada satu komponen, THEN THE OpenKinetic SHALL menghentikan sesi secara teratur dan membuang buffer sesuai Requirement 13.3.
3. WHEN pengguna memulai sesi baru setelah sesi sebelumnya berhenti atau gagal, THE OpenKinetic SHALL memulai pipeline dengan state bersih.

### Requirement 15: Engineering Targets

**User Story:** Sebagai developer, saya ingin target performa tercatat secara jujur, sehingga angka yang belum diukur tidak dianggap fakta.

#### Acceptance Criteria

1. THE OpenKinetic SHALL mendokumentasikan setiap Engineering_Target dengan label "belum terverifikasi" sampai Benchmark_Harness atau pengukuran end-to-end menghasilkan data.
2. WHEN pengukuran suatu Engineering_Target selesai, THE Benchmark_Harness SHALL menuliskan nilai terukur, mesin uji, dan versi model pada file hasil.
3. THE OpenKinetic SHALL menyediakan penghitung latency end-to-end (dari Audio_Frame diterima sampai Render_Frame yang memuat kata pertama dikirim) yang dapat dibaca oleh Benchmark_Harness.

### Requirement 16: Design System dan UI Craft

**User Story:** Sebagai kontributor open source, saya ingin tampilan dibangun dari token dan komponen yang divalidasi otomatis, sehingga UI tetap konsisten walaupun ditulis oleh banyak kontributor atau AI agent.

#### Acceptance Criteria

1. THE OpenKinetic SHALL mendefinisikan semua warna, font, radius, bayangan, dan spasi UI sebagai token dua lapis (primitives dan semantic roles) pada satu berkas CSS.
2. THE OpenKinetic SHALL menyediakan berkas `*.meta.json` untuk setiap komponen UI yang memuat `whenToUse`, `whenNotToUse`, dan `limits`.
3. WHEN `npm run validate:ui` dijalankan, THE OpenKinetic SHALL melaporkan setiap hex warna mentah, nilai arbitrary Tailwind, tag HTML yang digantikan komponen, dan pelanggaran `limits`, serta gagal bila ada pelanggaran.
4. THE OpenKinetic SHALL menjalankan `npm run validate:ui` pada CI.
5. WHEN pengguna mengaktifkan `prefers-reduced-motion`, THE Animation_Engine SHALL menampilkan perubahan kata hanya dengan crossfade opacity tanpa gerak skala atau posisi.
6. THE OpenKinetic SHALL memberi setiap kontrol interaktif indikator `:focus-visible` dan area target minimal 24x24 px.
7. THE OpenKinetic SHALL menganimasikan hanya properti `transform` dan `opacity` pada komponen UI, dan tidak memakai `transition: all`.

### Requirement 17: P1 dalam spec ini

**User Story:** Sebagai pengguna, saya ingin memilih mikrofon, melihat level audio, dan memilih backend STT lewat konfigurasi, sehingga saya dapat mendiagnosis sumber suara dan mengganti engine tanpa mengubah kode.

#### Acceptance Criteria

1. WHEN pengguna memilih perangkat mikrofon pada panel kontrol atau lewat flag `--mic <nama>`, THE Microphone_Capture SHALL memakai perangkat tersebut, dan jika perangkat tidak ada THE OpenKinetic SHALL melaporkan error yang menyebut nama perangkat dan menampilkan daftar perangkat yang tersedia.
2. WHILE sesi berjalan, THE OpenKinetic SHALL menampilkan level audio (RMS dalam dBFS, diperbarui paling sedikit 10 kali per detik) pada panel kontrol untuk setiap sumber aktif, tanpa menyertakan isi audio.
3. WHEN aplikasi dimulai, THE OpenKinetic SHALL membaca `config.json` hanya-baca dari direktori konfigurasi aplikasi untuk memilih backend STT dan port, dan nilai flag CLI SHALL menimpa nilai berkas.
4. IF `config.json` tidak valid, THEN THE OpenKinetic SHALL melaporkan error yang menyebut jalur berkas dan kunci yang salah, lalu memakai nilai default tanpa menimpa berkas.
5. THE OpenKinetic SHALL tidak menulis ke `config.json` (save configuration tetap Out of Scope).

### Requirement 18: Mesin online lewat Web Speech API Chrome

**User Story:** Sebagai streamer berbahasa Indonesia, saya ingin memakai pengenal suara Google lewat Chrome secara gratis, sehingga caption lebih akurat ketika saya rela audio dikirim ke Google.

#### Acceptance Criteria

1. THE OpenKinetic SHALL menawarkan mesin "Google via Chrome (online)" sebagai pilihan yang tidak pernah menjadi default.
2. WHEN mesin online dipilih, THE OpenKinetic SHALL menampilkan pemberitahuan bahwa audio dikirim ke layanan Google oleh Chrome dan bahwa mode ini butuh internet, sebelum sesi dimulai.
3. WHEN sesi online dimulai, THE OpenKinetic SHALL membuka halaman pengenal di Google Chrome dari Local_Server dengan token acak per sesi, dan tidak menangkap audio sendiri.
4. THE Local_Server SHALL menerima hasil pengenal hanya dari halaman dengan token sesi aktif dan `Origin` milik Local_Server sendiri.
5. THE OpenKinetic SHALL meneruskan hasil interim dan final melalui Reconciler dan EventHub yang sama dengan mesin lokal, sehingga overlay dan OBS berperilaku sama.
6. WHEN Chrome menghentikan pengenalan karena hening atau batas waktu, THE halaman SHALL memulainya kembali dengan jeda yang naik bila gagal berulang.
7. IF Chrome melaporkan izin mikrofon ditolak, mikrofon tidak ada, atau jaringan gagal, THEN THE OpenKinetic SHALL menampilkan pesan dan petunjuk perbaikan tanpa menghentikan sesi.
8. WHEN tab Chrome tertutup selama sesi, THE OpenKinetic SHALL meng-commit kata yang sudah tampil, memberi tahu pengguna, dan menyediakan tombol untuk membuka tab lagi.
9. WHEN sesi berhenti, THE Local_Server SHALL memutus halaman Chrome dan token sesi itu tidak berlaku lagi.

## Engineering Targets (belum terverifikasi)

Semua angka berikut adalah target awal, bukan hasil pengukuran, dan harus diuji pada perangkat Apple Silicon:

| Target | Nilai | Status |
|---|---|---|
| Latency kata partial pertama (ucapan mulai sampai kata tampil) | di bawah 800 ms p95 | belum terverifikasi |
| Latency Hypothesis final setelah segmen ditutup | di bawah 1500 ms p95 | belum terverifikasi |
| Real-time factor backend | di bawah 0,5 | belum terverifikasi |
| WER Bahasa Indonesia ucapan bersih | di bawah 15% | belum terverifikasi |
| Penggunaan CPU rata-rata pipeline penuh | di bawah 40% satu core performa | belum terverifikasi |
| Penggunaan memori | di bawah 1,5 GB termasuk model | belum terverifikasi |
| Jumlah revisi kata per segmen setelah reconciliation | di bawah 2 per kata rata-rata | belum terverifikasi |
| Frame rate render | 60 fps stabil | belum terverifikasi |

## Global Constraints

- Platform target PoC: macOS 13 atau lebih baru; Core Audio Process Taps hanya pada macOS 14.2 atau lebih baru.
- Bahasa implementasi inti: Rust; audio mikrofon via CPAL.
- Format audio internal: mono, float32, 16 kHz.
- VAD: Silero VAD, jendela 32 ms.
- Satu trait STT_Engine; dua backend: Whisper.cpp dan Sherpa-ONNX.
- Local_Server hanya terikat ke 127.0.0.1, port default 8787.
- Tidak ada penyimpanan audio atau transkrip; tidak ada panggilan jaringan untuk inferensi.
- Isi ucapan tidak boleh muncul di log.
- Dokumen dan antarmuka berbahasa Indonesia dengan istilah teknis Inggris tidak diterjemahkan.
- Windows (WASAPI) ditunda; Linux bukan target.
- Animation_Engine dan renderer ditulis di TypeScript (dikonfirmasi pengguna); inti pipeline tetap Rust.
- UI mengikuti skill `agent-design-system` (token, `*.meta.json`, validator) dan skill `craft` (Floor dan House values).

## Review Focus

Kelas input atau kondisi kegagalan yang tersirat dari spec tetapi mudah terlewat, urut dari yang paling mungkin:

1. Partial yang berkedip: engine merevisi kata di tengah kalimat berulang kali; pengguna mengharapkan kata dalam Stable_Prefix tidak berubah (Requirement 9.2, 9.4).
2. Hypothesis datang tidak berurutan atau terlambat dari segmen sebelumnya; pengguna mengharapkan urutan kata tetap benar (Requirement 9.5, 9.8, 9.9).
3. Izin macOS dicabut atau belum diberikan; pengguna mengharapkan pesan jelas, bukan keheningan (Requirement 1.4, 2.2).
4. Ucapan campuran Indonesia dan istilah Inggris (misalnya "deploy ke production"); pengguna mengharapkan istilah tidak rusak atau hilang (Requirement 8.5).
5. Ucapan terus-menerus lebih dari 30 detik tanpa jeda; pengguna mengharapkan teks tetap mengalir tanpa kata hilang di batas segmen (Requirement 4.4).

Tambahan yang perlu uji pada tahap tasks: perangkat audio berganti sample rate atau terputus di tengah sesi (Requirement 2.3, 3.2); port 8787 sudah dipakai (Requirement 12.6); klien OBS terhubung di tengah kalimat (Requirement 12.5).

## Rencana Implementasi (konvensi writing-plans)

Dokumen design dan tasks yang mengikuti spec ini harus:

- Dimulai dengan header plan (Goal, Architecture, Tech Stack, Spec, Global Constraints, Review Focus).
- Memecah pekerjaan menjadi task kecil yang masing-masing menghasilkan deliverable yang dapat diuji sendiri, dengan blok Files dan Interfaces (Consumes dan Produces).
- Memakai langkah TDD: tulis test gagal, jalankan, implementasi, jalankan sampai lulus, commit.
- Menyusun task dalam urutan: Reconciler (fungsi murni, mudah diuji) dan trait STT_Engine lebih dulu, lalu Audio_Capture dan VAD, lalu kedua backend, Animation_Engine, Local_Server, Floating_Overlay, dan terakhir Benchmark_Harness.
- Menempatkan satu test per baris Review Focus pada task pemilik kodenya.
