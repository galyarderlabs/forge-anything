// i18n: English is the default and the source copy. Indonesian is a
// dictionary over exact text nodes, toggled in the navbar and kept in
// localStorage. Untranslated strings stay English rather than break.
const id: Record<string, string> = {
  // Nav and footer
  'Skip to content': 'Lewati ke konten',
  'How it works': 'Cara kerjanya',
  'Comparison': 'Perbandingan',
  'Product': 'Produk',
  'Install': 'Pasang',
  'Docs': 'Dokumentasi',
  'Quick start': 'Mulai cepat',
  'Commands': 'Perintah',
  'Project': 'Proyek',
  'Releases': 'Rilis',
  'Sponsor': 'Sponsor',
  'The system around your AI agent. Intention to hopeback, proven at every stage.':
    'Sistem di sekeliling agent AI-mu. Dari niat sampai hopeback, terbukti di setiap tahap.',
  'Free software,': 'Perangkat lunak bebas,',
  // Hero
  'The system around your AI agent': 'Sistem di sekeliling agent AI-mu',
  'Your agent stops at a draft.': 'Agent-mu berhenti di draf.',
  'Forge makes it ship.': 'Forge membuatnya rilis.',
  'Skills define how each job is done, agents do it, departments own the outcome. One install reaches your harness, or a plain chatbot through MCP.':
    'Skills menentukan cara tiap pekerjaan dikerjakan, agents yang mengerjakan, departments yang bertanggung jawab atas hasilnya. Sekali pasang menjangkau harness-mu, atau chatbot biasa lewat MCP.',
  'Install Forge': 'Pasang Forge',
  'See one mission run': 'Lihat satu misi berjalan',
  'skills, method + exit rules': 'skills, metode + aturan selesai',
  'agents, soul + memory': 'agents, jiwa + memori',
  'departments at work': 'departments bekerja',
  'One billet rides the line: shaped at the press, crated at the gate, weighed at the balance, part of it carried back to the hopper.':
    'Satu billet berjalan di lini: dibentuk di press, dikemas di gerbang, ditimbang di neraca, sebagian dibawa kembali ke hopper.',
  'any chatbot via MCP': 'chatbot apa pun via MCP',
  // Showcase
  'The method': 'Metodenya',
  'Stop prompting. Start directing.': 'Berhenti prompting. Mulai mengarahkan.',
  'Skills carry the method and the exit criteria for each job. You say what done means; the agent stops improvising work that is already solved.':
    'Skills membawa metode dan kriteria selesai untuk tiap pekerjaan. Kamu tentukan arti selesai; agent berhenti mengimprovisasi pekerjaan yang sudah ada solusinya.',
  'Browse the skills': 'Lihat skills-nya',
  'Delivery': 'Pengiriman',
  'One install. Every agent you run.': 'Sekali pasang. Semua agent yang kamu pakai.',
  'Claude Code, Codex, Cursor, OpenCode, or a plain chatbot with no plugins at all. One MCP server carries the tools, the workflow, and the skills themselves.':
    'Claude Code, Codex, Cursor, OpenCode, atau chatbot biasa tanpa plugin sama sekali. Satu server MCP membawa tools, workflow, dan skills-nya.',
  'The machine': 'Mesinnya',
  'Hands on your actual computer.': 'Tangan di komputermu sendiri.',
  'Element by element on macOS, Windows, and Linux, narrated while it happens. The same desktop reaches your phone through /desktop.':
    'Elemen demi elemen di macOS, Windows, dan Linux, dinarasikan saat berjalan. Desktop yang sama sampai ke HP-mu lewat /desktop.',
  'Proof': 'Bukti',
  'Done means proven.': 'Selesai berarti terbukti.',
  'Tests before fixes, evidence before completion. Public, financial, and production actions wait for your approval, and anything taken can be undone byte for byte.':
    'Tes sebelum perbaikan, bukti sebelum dinyatakan selesai. Aksi publik, finansial, dan produksi menunggu persetujuanmu, dan apa pun yang diambil bisa dikembalikan byte demi byte.',
  // Flow
  'Work that earns,': 'Kerja yang menghasilkan,',
  'then gives back.': 'lalu memberi kembali.',
  'One flow runs a product, a company, or a life. Earning is a stage, not an afterthought, and part of it always returns.':
    'Satu alur menjalankan produk, perusahaan, atau hidup. Menghasilkan itu satu tahap, bukan pikiran belakangan, dan sebagiannya selalu kembali.',
  'Intention': 'Niat',
  'An idea worth keeping, with the reason it matters.': 'Ide yang layak disimpan, beserta alasan pentingnya.',
  'Goal': 'Tujuan',
  'Done has a definition before work starts.': 'Selesai punya definisi sebelum kerja dimulai.',
  'Shipped': 'Rilis',
  'Built, checked against evidence, put in front of people.': 'Dibangun, dicek dengan bukti, ditaruh di depan orang.',
  'Earned': 'Menghasilkan',
  'Priced, sold, collected. Income is a stage.': 'Dihargai, dijual, ditagih. Penghasilan itu satu tahap.',
  'Hopeback': 'Hopeback',
  'Part of the earning returns. The next intention starts there.':
    'Sebagian penghasilan kembali. Niat berikutnya mulai dari situ.',
  'returns to intention': 'kembali ke niat',
  // Catalog
  'Every piece,': 'Setiap bagian,',
  'one machine.': 'satu mesin.',
  'Nineteen more machines, each with one job, each running on its own. Skills already ran above. The line under it is what it does for you.':
    'Sembilan belas mesin lain, masing-masing satu pekerjaan, masing-masing berjalan sendiri. Skills sudah berjalan di atas. Baris di bawahnya adalah yang ia lakukan untukmu.',
  'Agents': 'Agents',
  'One agent per recurring job, memory included.': 'Satu agent per pekerjaan berulang, memori termasuk.',
  'Same everywhere.': 'Sama di mana pun.',
  'Hooks': 'Hooks',
  'Every session starts oriented, map injected once.': 'Setiap sesi mulai terarah, peta disuntikkan sekali.',
  'Planning': 'Perencanaan',
  'Goals break into checkable tasks first.': 'Tujuan dipecah jadi tugas yang bisa dicek dulu.',
  'Scaffold': 'Scaffold',
  'Seventeen departments, ready in one command.': 'Tujuh belas departments, siap dalam satu perintah.',
  'One binary. Scaffolds, serves, deploys, verifies.': 'Satu binary. Scaffold, serve, deploy, verifikasi.',
  'Plugins': 'Plugin',
  'Native plugins for every major harness.': 'Plugin native untuk setiap harness besar.',
  'A plain chatbot becomes agentic through MCP.': 'Chatbot biasa jadi agentic lewat MCP.',
  'Deploy': 'Deploy',
  'Your tunnel, your token, your machine.': 'Tunnel-mu, token-mu, mesinmu.',
  'Upgrade': 'Upgrade',
  'Checksum-verified releases, one command.': 'Rilis terverifikasi checksum, satu perintah.',
  'Browser': 'Browser',
  'Visible browser, persistent profile. Log in once.': 'Browser terlihat, profil persisten. Login sekali.',
  'Files and shell': 'File dan shell',
  'Atomic patches, not rewrites.': 'Patch atomik, bukan tulis ulang.',
  'Media': 'Media',
  'Images, video, and 3D ship with the work.': 'Gambar, video, dan 3D rilis bersama pekerjaannya.',
  'Voice': 'Suara',
  'Computer use narrates each step aloud.': 'Computer use menarasikan tiap langkah dengan suara.',
  'Memory': 'Memori',
  'What one session learns, the next one finds.': 'Yang dipelajari satu sesi, ditemukan sesi berikutnya.',
  'Schedule': 'Jadwal',
  'Recurring work runs and reports back.': 'Pekerjaan berulang berjalan dan melapor kembali.',
  'Company and proof': 'Perusahaan dan bukti',
  'Departments': 'Departments',
  'Seventeen, from engineering to life.': 'Tujuh belas, dari engineering sampai hidup.',
  'Company import': 'Impor perusahaan',
  'A whole agent company as one package.': 'Satu perusahaan agent utuh sebagai satu paket.',
  'Security': 'Keamanan',
  'Approval gates, byte-exact undo.': 'Gerbang persetujuan, undo persis per byte.',
  // Comparison split
  'Not a skill': 'Bukan koleksi',
  'collection.': 'skill.',
  'Skill collections cover coding. Forge is the system around the agent: company and life included, earning built into the flow, reachable from any harness or a plain chatbot.':
    'Koleksi skill menutupi coding. Forge adalah sistem di sekeliling agent: perusahaan dan hidup termasuk, menghasilkan terbangun di alurnya, terjangkau dari harness apa pun atau chatbot biasa.',
  'The full comparison': 'Perbandingan lengkapnya',
  'Start in one line': 'Mulai dalam satu baris',
  'Skills alone, for an agent that already has its tools:':
    'Skills saja, untuk agent yang sudah punya tools-nya:',
  'Then': 'Lalu',
  'and': 'dan',
  '. It checks the system end to end, PASS or fail per check.':
    '. Ia mengecek sistem dari ujung ke ujung, LULUS atau gagal per cek.',
  'Install guide': 'Panduan pasang',
  // Open source
  'Open source': 'Sumber terbuka',
  'Run it. Change it.': 'Jalankan. Ubah.',
  'Make it yours.': 'Jadikan milikmu.',
  'Star on GitHub': 'Beri bintang di GitHub',
  // FAQ
  'Questions,': 'Pertanyaan,',
  'answered plainly.': 'dijawab apa adanya.',
  'No roadmap promises. What Forge is, where it runs, and where the operator stays in command.':
    'Tanpa janji roadmap. Apa itu Forge, di mana ia berjalan, dan di mana operator tetap memegang kendali.',
  'Is Forge just a skill collection?': 'Apakah Forge cuma koleksi skill?',
  'No. Skills are one layer. Forge also carries agents with judgment and memory, departments that own outcomes, a scaffold, a CLI, harness plugins, and an MCP server with the tools to do the work.':
    'Tidak. Skills itu satu lapisan. Forge juga membawa agents dengan penilaian dan memori, departments yang bertanggung jawab atas hasil, scaffold, CLI, plugin harness, dan server MCP dengan tools untuk mengerjakan pekerjaannya.',
  'Which harnesses does it reach?': 'Harness apa saja yang dijangkau?',
  'Can a plain chatbot use it, with no harness?': 'Bisakah chatbot biasa memakainya, tanpa harness?',
  'Yes, if the chatbot plan allows custom MCP servers. Forge runs on your machine and deploy puts it behind your own Cloudflare tunnel, so Gemini, Claude, or ChatGPT can connect to the same tools and workflow.':
    'Bisa, kalau paket chatbot-nya mengizinkan server MCP kustom. Forge berjalan di mesinmu dan deploy menaruhnya di belakang tunnel Cloudflare-mu sendiri, jadi Gemini, Claude, atau ChatGPT bisa terhubung ke tools dan workflow yang sama.',
  'Where does my data go, and who can call Forge?': 'Dataku pergi ke mana, dan siapa yang bisa memanggil Forge?',
  'Is it ready to run production unattended?': 'Sudah siap menjalankan produksi tanpa pengawasan?',
  'No, and it is not built that way. Public, financial, and production actions wait for human approval, and completion needs evidence. Use Forge to move faster with the operator still in command, not to remove the operator.':
    'Tidak, dan memang tidak dibangun begitu. Aksi publik, finansial, dan produksi menunggu persetujuan manusia, dan penyelesaian butuh bukti. Pakai Forge untuk bergerak lebih cepat dengan operator tetap memegang kendali, bukan untuk menyingkirkan operator.',
  'What does it cost, and what is the license?': 'Berapa biayanya, dan apa lisensinya?',
  'Forge itself is free software under GPL-3.0-or-later. You can run, study, modify, and redistribute it under that license. It comes without warranty.':
    'Forge sendiri perangkat lunak bebas di bawah GPL-3.0-or-later. Kamu bisa menjalankan, mempelajari, mengubah, dan menyebarkannya lagi di bawah lisensi itu. Tanpa garansi.',
  // CTA
  'Give your agent': 'Beri agent-mu',
  'the system.': 'sistemnya.',
  'One command installs the system into every harness you run, or a plain chatbot through MCP. Proof at every stage.':
    'Satu perintah memasang sistemnya ke setiap harness yang kamu pakai, atau chatbot biasa lewat MCP. Bukti di setiap tahap.',
  'Current release': 'Rilis saat ini',
  'Free software': 'Perangkat lunak bebas',
  '9 harnesses': '9 harness',
  'Plus chatbot MCP': 'Plus MCP chatbot',
  'Your machine': 'Mesinmu',
  'Approval gates stay yours': 'Gerbang persetujuan tetap milikmu',
};

const KEY = 'forge-lang';
let originals: { node: Text; text: string }[] | null = null;

function collect() {
  if (originals) return originals;
  originals = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  let n: Node | null;
  while ((n = walker.nextNode())) {
    const t = n as Text;
    if (t.parentElement?.closest('script, style, code, .commit-list')) continue;
    if (t.textContent && id[t.textContent.trim()]) {
      originals.push({ node: t, text: t.textContent });
    }
  }
  return originals;
}

export function setLang(lang: 'en' | 'id') {
  for (const { node, text } of collect()) {
    node.textContent =
      lang === 'id' ? text.replace(text.trim(), id[text.trim()]) : text;
  }
  document.documentElement.lang = lang === 'id' ? 'id' : 'en';
  const btn = document.querySelector<HTMLButtonElement>('[data-lang-toggle]');
  if (btn) {
    btn.textContent = lang === 'id' ? 'EN' : 'ID';
    btn.setAttribute('aria-label', lang === 'id' ? 'Switch to English' : 'Ganti ke Bahasa Indonesia');
  }
  try { localStorage.setItem(KEY, lang); } catch {}
}

export function initLang() {
  let lang: 'en' | 'id' = 'en';
  try { if (localStorage.getItem(KEY) === 'id') lang = 'id'; } catch {}
  setLang(lang);
  document.querySelector('[data-lang-toggle]')?.addEventListener('click', () => {
    setLang(document.documentElement.lang === 'id' ? 'en' : 'id');
  });
}
