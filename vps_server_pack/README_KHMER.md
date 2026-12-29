# 📖 ការណែនាំអំពីការដំឡើង Vvc Remote Relay Server (ធ្វើជា VPS 24/7 ដោយប្រើ Link ថេររហូត)

កញ្ចប់ឯកសារនេះត្រូវបានបង្កើតឡើងសម្រាប់យកទៅដាក់នៅលើ **កុំព្យូទ័រមួយទៀត (Computer ទី ២)** ដើម្បីឱ្យវាក្លាយជា **ម៉ាស៊ីនបម្រើកណ្តាល (Central Signaling Server & WebRTC Relay)** ដំណើរការ ២៤ ម៉ោងក្នុងមួយថ្ងៃ ៧ ថ្ងៃក្នុងមួយសប្តាហ៍ ជំនួសឱ្យការជួល Cloud VPS។

---

## 🌟 ជម្រើសទី ១ (ណែនាំខ្លាំងបំផុត)៖ ប្រើ Link ថេររហូត មិនដែលប្តូរឡើយ (Permanent Fixed Domain)

នៅក្នុងកញ្ចប់នេះ មានភ្ជាប់ជាមួយ Domain ថេររួចជាស្រេច៖
> 🔗 Link អចិន្ត្រៃយ៍៖ **`https://uncombable-tari-brawly.ngrok-free.dev`**
> *(ទោះបីជាបិទកុំព្យូទ័រ ដាច់ភ្លើង ឬ Restart ប៉ុន្មានដង ក៏ Link នៅតែដដែល ១០០% មិនដែលប្តូរឡើយ)*

### 🚀 របៀបដំណើរការ (Step-by-Step)៖

#### ជំហានទី ១៖ ដំឡើង Python (ប្រសិនបើកុំព្យូទ័រទី ២ មិនទាន់មាន)
1. ទាញយក និងដំឡើង Python 3.10+ ពី៖ https://www.python.org/downloads/
2. **សំខាន់បំផុត៖** ពេលដំឡើង សូមកុំភ្លេចធិកយកប្រអប់ **"Add Python to PATH"**។

#### ជំហានទី ២៖ ចុចលើ Script ដំណើរការ
នៅក្នុង folder នេះ៖
- **ជម្រើស A (ដំណើរការធម្មតា)**៖ ចុចលើ **`START_NGROK_PERMANENT.bat`** (វានឹងបង្ហាញផ្ទាំងខ្មៅ និងបញ្ជាក់ថា Server កំពុងរត់)
- **ជម្រើស B (ដំណើរការស្ងាត់ ២៤/៧)**៖ ចុចលើ **`RUN_PERMANENT_BACKGROUND_24_7.vbs`** (វានឹងរត់នៅ Background ស្ងាត់ៗ មិនចង្អៀតអេក្រង់)

#### ជំហានទី ៣៖ កំណត់ឱ្យ Server ចាប់ផ្តើមស្វ័យប្រវត្តិពេលបើកកុំព្យូទ័រ (Auto-Start on Boot)
- គ្រាន់តែចុចលើ **`SETUP_AUTO_START_ON_BOOT.bat`** តែម្តងគត់!
- ពេលនេះ រាល់ពេលអ្នកបើកកុំព្យូទ័រ ឬ Restart កុំព្យូទ័រ Server នឹងរត់ដោយស្វ័យប្រវត្តិតែម្តង។

---

### 💻 របៀបប្រើនៅលើកុំព្យូទ័រផ្សេងទៀត (Client & Host)
នៅក្នុងកម្មវិធី **Vvc Remote** នៅលើកុំព្យូទ័រធ្វើការរបស់អ្នក ឬក្នុង `app/config.py`៖
- ខ្ញុំបានកំណត់ Link លំនាំដើមទៅជា **`https://uncombable-tari-brawly.ngrok-free.dev`** រួចជាស្រេច!
- ដូច្នេះអ្នកមិនបាច់កែសម្រួលអ្វីទាំងអស់ កម្មវិធីទាំងអស់នឹងស្វែងរក និងភ្ជាប់ទៅកាន់កុំព្យូទ័រ Server ទី ២ ដោយស្វ័យប្រវត្តិ!

---

## ⚙️ បញ្ជីឯកសារ និងមុខងារសំខាន់ៗ

| File | មុខងារ |
| :--- | :--- |
| **`START_NGROK_PERMANENT.bat`** | ចុច ១ Click ដើម្បីចាប់ផ្តើម Server ជាមួយ Link ថេរ (`https://uncombable-tari-brawly.ngrok-free.dev`) |
| **`RUN_PERMANENT_BACKGROUND_24_7.vbs`** | ដំណើរការ Server នៅ Background ស្ងាត់ៗ (គ្មានផ្ទាំង CMD រំខាន) |
| **`SETUP_AUTO_START_ON_BOOT.bat`** | កំណត់ឱ្យ Server ចាប់ផ្តើមស្វ័យប្រវត្តិពេលកុំព្យូទ័រ Restart ឬបើកឡើងវិញ |
| **`STOP_SERVER.bat`** | បិទដំណើរការ Server និង Network Tunnel ទាំងអស់ |
| **`START_SERVER.bat`** | ចាប់ផ្តើម Server ជាមួយ Cloudflare Tunnel (ជម្រើសបម្រុង) |
