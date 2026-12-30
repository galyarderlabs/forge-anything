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
  // Second pages: shared
  'Chatbot': 'Chatbot',
  'Copy': 'Salin',
  'Then check it:': 'Terus cek:',
  'MCP server': 'Server MCP',
  'Connect a chatbot': 'Sambungin chatbot',
  'Connect a chatbot | Forge Anything': 'Sambungin chatbot | Forge Anything',
  'Comparison | Forge Anything': 'Perbandingan | Forge Anything',
  'How it works | Forge Anything': 'Cara kerjanya | Forge Anything',
  'Install | Forge Anything': 'Install | Forge Anything',
  "Matt Pocock's skills": 'skills-nya Matt Pocock',
  'Comparison table': 'Tabel perbandingan',
  // Chatbot page
  'A plain chatbot,': 'Chatbot biasa,',
  'made agentic.': 'dibikin agentic.',
  'Connect a chatbot to the MCP and it can read files, run shell commands, and work the flow. It never installs the skills.':
    'Sambungin chatbot ke MCP dan dia bisa baca file, jalanin shell command, dan ngerjain alurnya. Dia nggak pernah install skills-nya.',
  'The steps': 'Langkahnya',
  'Install the CLI': 'Install CLI-nya',
  'On the machine that will run the MCP server:': 'Di mesin yang bakal jalanin server MCP-nya:',
  'Give the MCP an address the chatbot can reach': 'Kasih MCP-nya alamat yang bisa dijangkau chatbot',
  "Chatbots run in their company's cloud, so the server needs an HTTPS address.":
    'Chatbot jalan di cloud perusahaannya, jadi servernya butuh alamat HTTPS.',
  'sets up the tunnel, DNS, and bearer token through your own Cloudflare account, as services that keep running.':
    'yang nyiapin tunnel, DNS, sama bearer token lewat akun Cloudflare kamu sendiri, sebagai service yang terus jalan.',
  'It prints the public URL and the bearer token once. Save the token: anyone with it can call the MCP, and the MCP can read and write files and run shell commands, so do not publish the URL.':
    'Dia nge-print URL publik sama bearer token-nya sekali. Simpan token-nya: siapa pun yang punya bisa manggil MCP-nya, dan MCP-nya bisa baca-tulis file sama jalanin shell command, jadi jangan publish URL-nya.',
  'Connect the chatbot': 'Sambungin chatbot-nya',
  'Add the MCP URL as a custom MCP server in the chatbot, on a plan that allows custom MCP servers. Browser clients connect with OAuth at the same URL; the authorize screen asks for the bearer token as the secret. Per-chatbot notes are in':
    'Tambahin URL MCP-nya sebagai custom MCP server di chatbot, di plan yang ngizinin custom MCP server. Client browser nyambung pake OAuth di URL yang sama; layar authorize-nya minta bearer token sebagai secret. Catatan per chatbot ada di',
  'Ask it to work': 'Suruh dia kerja',
  'Files and shell, browser and desktop, memory, planning, scheduling, and the flow over them: intention to hopeback.':
    'File dan shell, browser dan desktop, memori, perencanaan, penjadwalan, dan alur di atasnya: intention sampai hopeback.',
  'Your machine, your account, your token.': 'Mesin kamu, akun kamu, token kamu.',
  'The server runs where you installed it, the tunnel is on your own Cloudflare account, and every HTTP call is behind the bearer token. Stopping the services and rotating the token are covered in':
    'Servernya jalan di tempat kamu install, tunnel-nya di akun Cloudflare kamu sendiri, dan tiap panggilan HTTP ada di belakang bearer token. Cara matiin service-nya dan rotasi token dibahas di',
  'Full chatbot guide': 'Panduan chatbot lengkap',
  // Comparison page
  'Skill collections cover coding.': 'Koleksi skills nutupin coding.',
  'Forge covers the work.': 'Forge nutupin kerjaannya.',
  "Forge is a system for work and life. Superpowers, Agent Skills, and Matt Pocock's skills are engineering skill collections, and all three are good. Pick what fits, or borrow across all four.":
    'Forge itu sistem buat kerja dan hidup. Superpowers, Agent Skills, dan skills-nya Matt Pocock itu koleksi skills engineering, dan ketiganya bagus. Pilih yang cocok, atau pinjam dari keempatnya.',
  'At a glance': 'Sekilas',
  'Aspect': 'Aspek',
  'Core idea': 'Ide intinya',
  'Skills, agents, commands, hooks, CLI, and MCP as one system, for work and life':
    'Skills, agents, commands, hooks, CLI, dan MCP sebagai satu sistem, buat kerja dan hidup',
  'A complete software development methodology built on composable skills':
    'Metodologi pengembangan software lengkap yang dibangun di atas skills yang bisa digabung-gabung',
  'Encode the full senior-engineering lifecycle as skills':
    'Ngodein lifecycle senior-engineering penuh sebagai skills',
  "One expert's Claude Code workflow, open-sourced and evolving":
    'Workflow Claude Code satu orang ahli, di-open-source dan terus berkembang',
  'Scope': 'Cakupannya',
  'Company and life: seventeen departments from Executive and Engineering to Finance, Legal, and Life':
    'Perusahaan dan hidup: tujuh belas departments dari Executive dan Engineering sampai Finance, Legal, dan Life',
  'Software development (coding)': 'Pengembangan software (coding)',
  'Product lifecycle for software (Define to Ship)': 'Lifecycle produk buat software (Define sampai Ship)',
  'Engineering and productivity (coding plus general workflow tools)':
    'Engineering dan produktivitas (coding plus tools workflow umum)',
  'Intention, goal, shipped, earned, hopeback; the loop ends at distribution':
    'Intention, goal, shipped, earned, hopeback; loop-nya berakhir di distribusi',
  'A single disciplined loop: brainstorm, plan, execute, review':
    'Satu loop disiplin: brainstorm, plan, execute, review',
  'A curated toolbox of focused, composable commands; grilling as the central primitive':
    'Toolbox terkurasi berisi command fokus yang bisa digabung; grilling sebagai primitif utamanya',
  'Yes:': 'Iya:',
  ', stdio by default, HTTP and OAuth for browser clients, deployable to the internet. Install the MCP, not the skills':
    ', stdio secara default, HTTP dan OAuth buat client browser, bisa di-deploy ke internet. Install MCP-nya, bukan skills-nya',
  'None mentioned in its README': 'Nggak disebut di README-nya',
  'Project scaffold': 'Scaffold project',
  'creates the project structure; skills reach the agent through the MCP or the harness plugin':
    'bikin struktur project-nya; skills nyampe ke agent lewat MCP atau plugin harness',
  'No (uses git worktrees for isolation, not a project scaffold)':
    'Nggak (pake git worktrees buat isolasi, bukan scaffold project)',
  'No (starts from a spec, not a scaffolded repo)': 'Nggak (mulai dari spec, bukan repo hasil scaffold)',
  'No (a per-repo setup skill configures an existing repo)':
    'Nggak (skill setup per-repo yang ngatur repo yang udah ada)',
  'License': 'Lisensi',
  'Best for': 'Paling cocok buat',
  'Running a whole company or life workflow with an agent, and giving any agent or chatbot the tools plus the workflow through the MCP':
    'Jalanin workflow perusahaan atau hidup secara utuh pake agent, dan ngasih agent atau chatbot apa pun tools plus workflow-nya lewat MCP',
  'Long, autonomous, reasoning-heavy coding runs you hand off and review later':
    'Run coding panjang, otonom, berat di reasoning yang kamu serahin dan review belakangan',
  'Driving a feature through every phase with a human checkpoint at each':
    'Ngedorong satu fitur lewat tiap fase dengan checkpoint manusia di tiap fasenya',
  'A pragmatic, battle-tested daily loop, strongest at getting requirements right before code':
    'Loop harian yang pragmatis dan udah teruji, paling kuat di benerin requirement sebelum coding',
  'A note on evidence:': 'Catatan soal bukti:',
  'this comparison is based on the four repos\' own docs, as read in November 2026. There is no controlled head-to-head experiment for Forge Anything, and no benchmark is claimed here. None of the four is "best" in the abstract; it depends on the work in front of you.':
    'perbandingan ini berdasarkan docs keempat repo itu sendiri, yang dibaca November 2026. Nggak ada eksperimen head-to-head terkontrol buat Forge Anything, dan nggak ada benchmark yang diklaim di sini. Nggak ada satu pun dari keempatnya yang "paling bagus" secara abstrak; tergantung kerjaan di depan kamu.',
  'The trade-offs on this side: the full repo is large and still being cut down to what earns its place, and there is no in-repo skill-behavior eval framework yet, so a skill regression is caught by the smoke test and CI, not by a catalog-wide eval. The full side-by-side, including install paths and quality measurement, is in':
    'Trade-off di sisi ini: repo penuhnya gede dan masih dipangkas ke yang emang layak dipertahankan, dan belum ada framework eval perilaku skill di dalam repo, jadi regresi skill ketangkep smoke test dan CI, bukan eval sekatalog. Perbandingan lengkapnya, termasuk jalur install dan pengukuran kualitas, ada di',
  // How it works page
  'A goal in.': 'Goal masuk.',
  'Shipped work out.': 'Kerjaan shipped keluar.',
  'A goal goes in, in plain words. Shipped work comes out, earns, and gives back.':
    'Goal masuk, pake kata-kata biasa. Kerjaan shipped keluar, ngasilin, dan ngasih balik.',
  'The pieces': 'Bagian-bagiannya',
  'How each job is done': 'Cara tiap kerjaan dikerjain',
  'One skill per job: steps, exit criteria, and the operating protocols. The method lives in the skill, nowhere else.':
    'Satu skill buat tiap kerjaan: langkah, kriteria beres, dan protokol operasinya. Metodenya hidup di skill-nya, nggak di tempat lain.',
  'Who does it': 'Siapa yang ngerjain',
  'One agent per recurring job, three files:': 'Satu agent buat tiap kerjaan berulang, tiga file:',
  'for judgment,': 'buat penilaian,',
  'for memory,': 'buat memori,',
  'for the summary. It never grades its own work.': 'buat ringkasannya. Dia nggak pernah nilai kerjaannya sendiri.',
  'When it starts': 'Kapan mulainya',
  '. One line starts the work instead of explaining it.': '. Satu baris mulai kerjaannya, bukan ngejelasinnya.',
  'Where the pieces live': 'Di mana bagian-bagiannya tinggal',
  'Related work grouped under lead agents, so every job has a home and a proof standard.':
    'Kerjaan yang nyambung dikelompokin di bawah lead agents, jadi tiap kerjaan punya rumah dan standar buktinya.',
  'How the agent knows the system': 'Cara agent kenal sistemnya',
  'Hooks and the bootstrap': 'Hooks dan bootstrap-nya',
  'One hook per harness injects the bootstrap map once per session. The agent reads the map first.':
    'Satu hook buat tiap harness nyuntik peta bootstrap sekali per sesi. Agent baca petanya dulu.',
  'How the pieces reach the agent': 'Cara bagian-bagiannya nyampe ke agent',
  'CLI, MCP, scaffold, plugins': 'CLI, MCP, scaffold, plugin',
  'The scaffold builds the project. The MCP serves skills, agents, and commands in layers: project first, then':
    'Scaffold-nya bangun project-nya. MCP-nya nyajiin skills, agents, dan commands berlapis: project dulu, terus',
  ', then the copy in the binary. Native plugins cover the main harnesses.':
    ', terus salinan di binary-nya. Plugin native nutupin harness-harness utamanya.',
  'Seventeen departments': 'Tujuh belas departments',
  'The scaffold creates all seventeen. Engineering is one of them.':
    'Scaffold-nya bikin ketujuh belasnya. Engineering salah satunya.',
  'The flow': 'Alurnya',
  'Five stages, one loop. Plan, build, verify run inside goal to shipped.':
    'Lima tahap, satu loop. Plan, build, verify jalan di dalam goal sampai shipped.',
  'An idea worth keeping, handed over in plain words.': 'Ide yang layak disimpan, diserahin pake kata-kata biasa.',
  'The goal gets a plan, with the rules and the workflow that fit it.':
    'Goal-nya dapet plan, sama aturan dan workflow yang cocok buat dia.',
  'Plan it, build it, check every claim against evidence, ship it. Nothing ships unverified.':
    'Rencanain, bangun, cek tiap klaim pake bukti, ship. Nggak ada yang ship tanpa terverifikasi.',
  'The shipped work is priced, sold, and collected.': 'Kerjaan yang shipped dikasih harga, dijual, duitnya masuk.',
  'Part of what was earned returns as skills, tools, time, or money. The next cycle starts there.':
    'Sebagian hasilnya balik sebagai skills, tools, waktu, atau duit. Siklus berikutnya mulai dari situ.',
  'Output lands as changes: a commit, a PR, department notes. Never a draft that stops halfway.':
    'Output-nya mendarat sebagai perubahan: commit, PR, catatan department. Nggak pernah draft yang berhenti di tengah jalan.',
  'Where things live': 'Di mana semuanya tinggal',
  ': the seven phases in full': ': tujuh fasenya secara lengkap',
  'End-to-end example': 'Contoh end-to-end',
  ': one mission run start to finish, goal to release': ': satu misi jalan dari awal sampai akhir, goal sampai release',
  ': get it running in a project and in your harness': ': jalanin di project dan di harness kamu',
  ': every command, when to use it, and what it returns': ': tiap command, kapan dipakenya, dan apa yang dia balikin',
  // Install page
  'One install.': 'Sekali install.',
  'Then verify it.': 'Terus verifikasi.',
  'The prebuilt CLI, the skills alone, or the native plugin for your harness. No clone: the skills and agents are inside the binary.':
    'CLI prebuilt-nya, skills-nya aja, atau plugin native buat harness kamu. Tanpa clone: skills dan agents-nya ada di dalam binary.',
  '1. The CLI, prebuilt': '1. CLI-nya, prebuilt',
  'Linux and macOS. The script downloads the binary from the latest release and verifies its SHA256 checksum.':
    'Linux dan macOS. Script-nya download binary dari release terbaru dan verifikasi checksum SHA256-nya.',
  'On Windows, in PowerShell:': 'Di Windows, di PowerShell:',
  'Then start a project clean and check the system end to end:':
    'Terus mulai project bersih dan cek sistemnya end to end:',
  'creates docs, departments, and the': 'bikin docs, departments, dan',
  'layout.': 'layout-nya.',
  'checks the system end to end. From source, with Rust 1.85+:':
    'ngecek sistemnya end to end. Dari source, pake Rust 1.85+:',
  '2. The harness plugin': '2. Plugin harness-nya',
  'Claude Code, OMP/Pi, Codex, Cursor, Antigravity, OpenCode, Copilot CLI, Hermes. The plugin includes skills, agents, commands, hooks, and the MCP server. Per-harness steps:':
    'Claude Code, OMP/Pi, Codex, Cursor, Antigravity, OpenCode, Copilot CLI, Hermes. Plugin-nya termasuk skills, agents, commands, hooks, dan server MCP. Langkah per harness:',
  '3. Just the skills': '3. Skills-nya aja',
  'The method without the CLI. Add': 'Metodenya tanpa CLI. Tambahin',
  'for scripts and CI.': 'buat script dan CI.',
  'The MCP includes more.': 'MCP-nya termasuk lebih banyak.',
  'Method plus tools, to any agent or a regular chatbot. No plugin path? Take the':
    'Metode plus tools, ke agent apa pun atau chatbot biasa. Nggak ada jalur plugin? Ambil',
  'chatbot route': 'jalur chatbot',
  'Next': 'Berikutnya',
  ': install and first run, step by step, through putting the MCP on the internet':
    ': install dan run pertama, langkah demi langkah, sampai masang MCP-nya ke internet',
  ': every subcommand, its flags, and what it does': ': tiap subcommand, flag-nya, dan apa yang dia lakuin',
  ': the tools, install, and how to run it': ': tools-nya, install-nya, dan cara jalaninnya',
  ': any chatbot that speaks MCP, step by step': ': chatbot apa pun yang bisa MCP, langkah demi langkah',
  ': put the MCP server on the internet through your own Cloudflare account':
    ': pasang server MCP-nya ke internet lewat akun Cloudflare kamu sendiri',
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

let attrOriginals: { el: Element; attr: string; text: string }[] | null = null;
let titleOriginal: string | null = null;

function collectAttrs() {
  if (attrOriginals) return attrOriginals;
  attrOriginals = [];
  for (const el of document.querySelectorAll('[data-label], [aria-label]')) {
    for (const attr of ['data-label', 'aria-label']) {
      const text = el.getAttribute(attr);
      if (text && id[text.trim()]) attrOriginals.push({ el, attr, text });
    }
  }
  return attrOriginals;
}

export function setLang(lang: 'en' | 'id') {
  for (const { node, text } of collect()) {
    node.textContent =
      lang === 'id' ? text.replace(text.trim(), id[text.trim()]) : text;
  }
  for (const { el, attr, text } of collectAttrs()) {
    el.setAttribute(attr, lang === 'id' ? id[text.trim()] : text);
  }
  if (titleOriginal === null) titleOriginal = document.title;
  document.title =
    lang === 'id' && id[titleOriginal.trim()] ? id[titleOriginal.trim()] : titleOriginal;
  document.documentElement.lang = lang === 'id' ? 'id' : 'en';
  const btn = document.querySelector<HTMLButtonElement>('[data-lang-toggle]');
  if (btn) {
    btn.textContent = lang === 'id' ? 'EN' : 'ID';
    btn.setAttribute('aria-label', lang === 'id' ? 'Switch to English' : 'Ganti ke Bahasa Indonesia');
  }
  try { localStorage.setItem(KEY, lang); } catch {}
}

export function initLang() {
  const base = document.documentElement.dataset.base || '/';
  const onIdRoute = location.pathname.startsWith(`${base}id/`);
  let lang: 'en' | 'id' = onIdRoute ? 'id' : 'en';
  if (!onIdRoute) {
    try { if (localStorage.getItem(KEY) === 'id') lang = 'id'; } catch {}
  }
  setLang(lang);
  document.querySelector('[data-lang-toggle]')?.addEventListener('click', () => {
    // The toggle goes to the other language's real route (/id/... or back),
    // so each language has its own indexable URL.
    const rel = location.pathname.slice(base.length).replace(/^id\//, '');
    const target = onIdRoute ? `${base}${rel}` : `${base}id/${rel}`;
    try { localStorage.setItem(KEY, onIdRoute ? 'en' : 'id'); } catch {}
    location.assign(target);
  });
}
