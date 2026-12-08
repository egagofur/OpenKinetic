# Engineering targets

Semua angka di bawah adalah target awal, bukan hasil pengukuran. Status berubah dari "belum terverifikasi" hanya setelah `okbench` atau pengukuran end-to-end menghasilkan data, dengan mesin uji dan versi model dicatat (Requirement 15).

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
