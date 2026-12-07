# Checklist Phase 5

- [x] TUI: panel setelan terpadu `/setup`, tombol ketuk, dan uji render headless
- [x] TUI: tampilan bergaya opencode (palet near-black, rel kiri, kotak pesan, footer redup)
- [x] TUI: `/model` tanpa nama membuka panel, `/api [key]` menyimpan key 0600 (disamarkan)
- [x] TUI: tangkapan mouse — ketuk tombol/baris panel, geser untuk menggulir
- [ ] Uji di Termux: ketuk tombol, geser transkrip, simpan key lewat panel

# Checklist Phase 1

- [x] Workspace Rust, core dan app
- [x] Klien AI + fallback + daftar model (tes)
- [x] Cek update dari GitHub Release (tes)
- [x] UI: sidebar, chat, pengaturan, tim/laporan (placeholder)
- [x] cargo check UI native
- [ ] Verifikasi di GitHub: workflow Web (wasm) hijau
- [ ] Verifikasi di GitHub: workflow APK hijau, APK terpasang di HP
- [ ] Uji di HP: simpan key, ambil model, kirim chat, cek update

# Checklist Phase 2

- [x] Core: tim bawaan, parse rencana, orchestrator (7 tes mock)
- [x] App: simpan agen, halaman Tim (edit/tambah/hapus), bubble rencana/serah-terima, tab Laporan, maks langkah
- [ ] Uji di HP: pertanyaan kompleks memicu delegasi, laporan muncul

# Checklist Phase 4

- [x] Core: `provider`/`model` per agen (kosong = ikut pengaturan global)
- [x] Core: mode diskusi round-robin, gate presence, sebutan `@nama` sampai 2 putaran (9 tes mock)
- [x] App: tab Diskusi (roster + status agen), fallback "Lanjut di Chat" bila diskusi gagal, field provider/model per agen di halaman Tim
- [ ] Uji di HP: diskusi agen beda provider, sebut @nama untuk ronde kedua

# Checklist Phase 3

- [x] Core: presence (jadwal, ngopi, makan, tidur, bangunkan), gate di orchestrator, markdown aman (40 tes)
- [x] App: avatar beranimasi, jadwal per agen, prompt Bangunkan/Lewati, laporan markdown + salin/unduh
- [x] docs/: panduan + viewer, disalin ke Pages di /docs/
- [ ] Uji di HP: agen tidur memicu prompt, unduh .md berjalan di WebView

# Checklist Phase 6 (v0.4.0)

- [x] Core: 9 provider baru (Groq, Cerebras, Mistral, SambaNova, NVIDIA NIM, GitHub Models, Cloudflare, Hugging Face, Pollinations)
- [x] Core: rantai failover lintas provider + cooldown (429 per menit/harian, 401/402/404/5xx/jaringan), tersambung ke Chat, Diskusi, dan tool loop
- [x] Core: TTS (suara perangkat + kloning Fish Audio, suara per agen, pembersih teks)
- [x] App: tema gelap ala opencode, kartu Auto-switch (urutan rantai, reset cooldown), kartu Suara, Mode Mata layar penuh
- [ ] Uji di HP: semua provider punya key, matikan satu key lalu cek pindah otomatis
- [ ] Uji di HP: suara perangkat bahasa Indonesia, latih suara dari berkas audio (file chooser di WebView)
- [ ] Uji di HP: Mode Mata layar penuh, tetap menyala, ketuk untuk mengetik
- [ ] Verifikasi workflow Web (wasm) dan APK hijau setelah perubahan ini

## Phase 7: TUI Termux (gaya Claude Code)
- [x] UI satu kolom: banner, penanda ●/⎿, diff berwarna, kotak input, footer ketuk
- [x] Panel konfirmasi bernomor (panah, Enter, 1/2/3, y/a/n, ketuk)
- [x] AI memilih dan mengubah berkas sendiri dari prompt
- [x] Auto-switch provider + /chain, /key, /switch
- [x] Perencana lokal (peta proyek, kandidat berkas, pangkas riwayat) untuk hemat token
- [x] Tool CLI Termux (gh, git, cargo, rg) lewat run_command, tanpa prompt interaktif
- [ ] Uji di perangkat Termux nyata
