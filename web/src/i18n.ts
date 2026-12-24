// i18n: English is the default and the source copy. Indonesian is a
// dictionary over exact text nodes, toggled in the navbar and kept in
// localStorage. Untranslated strings stay English rather than break.
const id: Record<string, string> = {
  // Nav and footer
  'Skip to content': 'Langsung ke isi',
  'How it works': 'Cara kerjanya',
  'Comparison': 'Perbandingan',
  'Product': 'Product',
  'Install': 'Install',
  'Docs': 'Docs',
  'Quick start': 'Quick start',
  'Commands': 'Commands',
  'Project': 'Project',
  'Releases': 'Releases',
  'Sponsor': 'Sponsor',
  'The system around your AI agent. Intention to hopeback, proven at every stage.':
    'Sistem di sekeliling agent AI kamu. Dari intention sampai hopeback, ada buktinya di tiap tahap.',
  'Free software,': 'Perangkat lunak bebas,',
  // Hero
  'The system around your AI agent': 'Sistem di sekeliling agent AI kamu',
  'Your agent stops at a draft.': 'Agent kamu berhenti di draft.',
  'Forge makes it ship.': 'Forge yang bikin dia ship.',
  'Skills define how each job is done, agents do it, departments own the outcome. One install reaches your harness, or a plain chatbot through MCP.':
    'Skills yang nentuin cara tiap kerjaan dikerjain, agents yang ngerjain, departments yang tanggung jawab hasilnya. Sekali install langsung nyampe ke harness kamu, atau ke chatbot biasa lewat MCP.',
  'Install Forge': 'Install Forge',
  'See one mission run': 'Lihat satu misi jalan',
  'skills, method + exit rules': 'skills, metode + aturan beres',
  'agents, soul + memory': 'agents, soul + memori',
  'departments at work': 'departments yang kerja',
  'One billet rides the line: shaped at the press, crated at the gate, weighed at the balance, part of it carried back to the hopper.':
    'Satu billet jalan di lini: dibentuk di press, dikemas di gerbang, ditimbang, sebagian dibawa balik ke hopper.',
  'any chatbot via MCP': 'chatbot apa pun via MCP',
  // Showcase
  'The method': 'Metodenya',
  'Stop prompting. Start directing.': 'Stop prompting. Mulai ngarahin.',
  'Skills carry the method and the exit criteria for each job. You say what done means; the agent stops improvising work that is already solved.':
    'Skills bawa metode sama kriteria beresnya tiap kerjaan. Kamu yang nentuin beres itu kayak apa; agent berhenti ngarang-ngarang buat kerjaan yang solusinya udah ada.',
  'Browse the skills': 'Intip skills-nya',
  'Delivery': 'Pengiriman',
  'One install. Every agent you run.': 'Sekali install. Semua agent yang kamu pake.',
  'Claude Code, Codex, Cursor, OpenCode, or a plain chatbot with no plugins at all. One MCP server carries the tools, the workflow, and the skills themselves.':
    'Claude Code, Codex, Cursor, OpenCode, atau chatbot biasa yang nggak punya plugin sama sekali. Satu server MCP yang bawa tools, workflow, sama skills-nya.',
  'The machine': 'Mesinnya',
  'Hands on your actual computer.': 'Tangan di komputer kamu sendiri.',
  'Element by element on macOS, Windows, and Linux, narrated while it happens. The same desktop reaches your phone through /desktop.':
    'Elemen demi elemen di macOS, Windows, sama Linux, sambil dinarasikan pas jalan. Desktop yang sama bisa kamu buka dari HP lewat /desktop.',
  'Proof': 'Bukti',
  'Done means proven.': 'Beres itu artinya ada buktinya.',
  'Tests before fixes, evidence before completion. Public, financial, and production actions wait for your approval, and anything taken can be undone byte for byte.':
    'Tes dulu baru benerin, bukti dulu baru bilang beres. Aksi publik, duit, sama produksi nunggu persetujuan kamu, dan apa pun yang keambil bisa dibalikin persis byte demi byte.',
  // Flow
  'Work that earns,': 'Kerja yang ngasilin,',
  'then gives back.': 'terus ngasih balik.',
  'One flow runs a product, a company, or a life. Earning is a stage, not an afterthought, and part of it always returns.':
    'Satu alur buat jalanin produk, perusahaan, atau hidup. Ngasilin duit itu satu tahap sendiri, bukan sisa pikiran, dan sebagiannya selalu balik.',
  'Intention': 'Intention',
  'An idea worth keeping, with the reason it matters.': 'Ide yang layak disimpan, sama alasan kenapa dia penting.',
  'Goal': 'Goal',
  'Done has a definition before work starts.': 'Beres itu definisinya jelas sebelum mulai kerja.',
  'Shipped': 'Shipped',
  'Built, checked against evidence, put in front of people.': 'Dibangun, dicek pake bukti, ditaruh di depan orang.',
  'Earned': 'Earned',
  'Priced, sold, collected. Income is a stage.': 'Dikasih harga, dijual, duitnya masuk. Ngasilin itu satu tahap.',
  'Hopeback': 'Hopeback',
  'Part of the earning returns. The next intention starts there.':
    'Sebagian hasilnya balik. Intention berikutnya mulai dari situ.',
  'returns to intention': 'balik ke intention',
  // Catalog
  'Every piece,': 'Tiap bagian,',
  'one machine.': 'satu mesin.',
  'Nineteen more machines, each with one job, each running on its own. Skills already ran above. The line under it is what it does for you.':
    'Sembilan belas mesin lainnya, masing-masing satu kerjaan, masing-masing jalan sendiri. Skills udah jalan di atas. Baris di bawahnya itu yang dia lakuin buat kamu.',
  'Agents': 'Agents',
  'One agent per recurring job, memory included.': 'Satu agent buat tiap kerjaan yang berulang, memorinya ikut.',
  'Same everywhere.': 'Sama di mana aja.',
  'Hooks': 'Hooks',
  'Every session starts oriented, map injected once.': 'Tiap sesi mulai udah tau arah, petanya disuntik sekali.',
  'Planning': 'Perencanaan',
  'Goals break into checkable tasks first.': 'Goal dipecah dulu jadi tugas-tugas yang bisa dicek.',
  'Scaffold': 'Scaffold',
  'Seventeen departments, ready in one command.': 'Tujuh belas departments, siap dalam satu command.',
  'One binary. Scaffolds, serves, deploys, verifies.': 'Satu binary. Scaffold, serve, deploy, verify.',
  'Plugins': 'Plugin',
  'Native plugins for every major harness.': 'Plugin native buat tiap harness besar.',
  'A plain chatbot becomes agentic through MCP.': 'Chatbot biasa jadi agentic lewat MCP.',
  'Deploy': 'Deploy',
  'Your tunnel, your token, your machine.': 'Tunnel kamu, token kamu, mesin kamu.',
  'Upgrade': 'Upgrade',
  'Checksum-verified releases, one command.': 'Release yang checksum-nya terverifikasi, satu command.',
  'Browser': 'Browser',
  'Visible browser, persistent profile. Log in once.': 'Browser-nya kelihatan, profilnya awet. Login sekali aja.',
  'Files and shell': 'File dan shell',
  'Atomic patches, not rewrites.': 'Patch atomik, bukan nulis ulang.',
  'Media': 'Media',
  'Images, video, and 3D ship with the work.': 'Gambar, video, sama 3D ikut rilis bareng kerjaannya.',
  'Voice': 'Suara',
  'Computer use narrates each step aloud.': 'Computer use ngomongin tiap langkahnya pake suara.',
  'Memory': 'Memori',
  'What one session learns, the next one finds.': 'Yang dipelajari satu sesi, ketemu lagi di sesi berikutnya.',
  'Schedule': 'Jadwal',
  'Recurring work runs and reports back.': 'Kerjaan berulang jalan sendiri terus lapor balik.',
  'Company and proof': 'Perusahaan sama bukti',
  'Departments': 'Departments',
  'Seventeen, from engineering to life.': 'Tujuh belas, dari engineering sampe urusan hidup.',
  'Company import': 'Impor perusahaan',
  'A whole agent company as one package.': 'Satu perusahaan agent utuh dalam satu paket.',
  'Security': 'Keamanan',
  'Approval gates, byte-exact undo.': 'Gerbang persetujuan, undo persis per byte.',
  // Comparison split
  'Not a skill': 'Bukan koleksi',
  'collection.': 'skill.',
  'Skill collections cover coding. Forge is the system around the agent: company and life included, earning built into the flow, reachable from any harness or a plain chatbot.':
    'Koleksi skill cuma nutupin coding. Forge itu sistem di sekeliling agent: perusahaan sama hidup ikut, ngasilin duit udah kebangun di alurnya, bisa dijangkau dari harness apa pun atau chatbot biasa.',
  'The full comparison': 'Perbandingan lengkapnya',
  'Start in one line': 'Mulai dari satu baris',
  'Skills alone, for an agent that already has its tools:':
    'Skills-nya aja, buat agent yang tools-nya udah ada:',
  'Then': 'Lalu',
  'and': 'dan',
  '. It checks the system end to end, PASS or fail per check.':
    '. Dia ngecek sistemnya dari ujung ke ujung, LULUS atau gagal per cek.',
  'Install guide': 'Panduan install',
  // Open source
  'Open source': 'Open source',
  'Run it. Change it.': 'Jalanin. Ubah.',
  'Make it yours.': 'Bikin jadi punya kamu.',
  'Star on GitHub': 'Star di GitHub',
  // FAQ
  'Questions,': 'Pertanyaan,',
  'answered plainly.': 'dijawab blak-blakan.',
  'No roadmap promises. What Forge is, where it runs, and where the operator stays in command.':
    'Nggak ada janji roadmap. Forge itu apa, jalan di mana, dan di mana operator tetap yang pegang kendali.',
  'Is Forge just a skill collection?': 'Forge cuma koleksi skill doang?',
  'No. Skills are one layer. Forge also carries agents with judgment and memory, departments that own outcomes, a scaffold, a CLI, harness plugins, and an MCP server with the tools to do the work.':
    'Nggak. Skills itu cuma satu lapisan. Forge juga bawa agents yang punya penilaian sama memori, departments yang tanggung jawab hasil, scaffold, CLI, plugin harness, sama server MCP dengan tools buat ngerjain kerjaannya.',
  'Which harnesses does it reach?': 'Harness apa aja yang bisa dijangkau?',
  'Can a plain chatbot use it, with no harness?': 'Chatbot biasa bisa pake, tanpa harness?',
  'Yes, if the chatbot plan allows custom MCP servers. Forge runs on your machine and deploy puts it behind your own Cloudflare tunnel, so Gemini, Claude, or ChatGPT can connect to the same tools and workflow.':
    'Bisa, asal paket chatbot-nya ngizinin server MCP custom. Forge jalan di mesin kamu, deploy naruh dia di belakang tunnel Cloudflare kamu sendiri, jadi Gemini, Claude, atau ChatGPT bisa nyambung ke tools sama workflow yang sama.',
  'Where does my data go, and who can call Forge?': 'Data aku ke mana, dan siapa yang bisa manggil Forge?',
  'Is it ready to run production unattended?': 'Udah siap jalanin produksi tanpa diawasi?',
  'No, and it is not built that way. Public, financial, and production actions wait for human approval, and completion needs evidence. Use Forge to move faster with the operator still in command, not to remove the operator.':
    'Nggak, dan emang nggak dibangun buat itu. Aksi publik, duit, sama produksi nunggu persetujuan manusia, dan beres itu butuh bukti. Pake Forge buat gerak lebih cepet dengan operator tetap pegang kendali, bukan buat nyingkirin operatornya.',
  'What does it cost, and what is the license?': 'Bayar berapa, lisensinya apa?',
  'Forge itself is free software under GPL-3.0-or-later. You can run, study, modify, and redistribute it under that license. It comes without warranty.':
    'Forge-nya sendiri gratis, lisensi GPL-3.0-or-later. Kamu boleh jalanin, pelajari, ubah, sebarin lagi di bawah lisensi itu. Tanpa garansi.',
  // CTA
  'Give your agent': 'Kasih agent kamu',
  'the system.': 'sistemnya.',
  'One command installs the system into every harness you run, or a plain chatbot through MCP. Proof at every stage.':
    'Satu command masang sistemnya ke tiap harness yang kamu pake, atau ke chatbot biasa lewat MCP. Ada buktinya di tiap tahap.',
  'Current release': 'Release sekarang',
  'Free software': 'Gratis, open source',
  '9 harnesses': '9 harness',
  'Plus chatbot MCP': 'Plus chatbot lewat MCP',
  'Your machine': 'Mesin kamu',
  'Approval gates stay yours': 'Gerbang persetujuan tetap punya kamu',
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
