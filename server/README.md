---
title: Vvc Remote Central Relay
emoji: 📡
colorFrom: red
colorTo: indigo
sdk: docker
app_port: 7860
pinned: false
---

# Vvc Remote Central Signaling Relay Server

This is the Central Signaling and Rendezvous Relay Server for **Vvc Remote Desktop**.
It enables computers worldwide across different networks, NATs, and firewalls to discover and connect to each other instantly.

---

## របៀបបង្កើតនៅលើ Hugging Face Spaces (Free 100% — រយៈពេល ២ នាទី)

### ជំហានទី ១: បង្កើត Space
1. ចូលទៅកាន់ [huggingface.co/new-space](https://huggingface.co/new-space)
2. បញ្ចូលព័ត៌មានដូចខាងក្រោម៖
   - **Space name**: `vvc-relay` (ឬឈ្មោះតាមចិត្ត)
   - **License**: `mit`
   - **Select the Space SDK**: ជ្រើសរើស **Docker** -> យក **Blank**
   - **Space hardware**: ជ្រើសរើស **CPU basic - Free (2 vCPU · 16 GB RAM)**
   - **Visibility**: ជ្រើសរើស **Public**
3. ចុច **Create Space**

### ជំហានទី ២: Upload File ទាំង ៣ នេះចូលក្នុង Space
អ្នកគ្រាន់តែចុច **"Files"** -> **"Add file"** -> **"Upload files"** រួចទាញបញ្ចូល file ទាំងនេះពី folder `server/`៖
1. `Dockerfile`
2. `requirements.txt`
3. `relay_server.py`

### ជំហានទី ៣: ទទួលបាន Direct Link យកមកប្រើ
នៅពេល Space build ចប់ (ប្រហែល ១ នាទី)៖
- ចុចលើសញ្ញា **បីចុច (...)** នៅជ្រុងខាងស្ដាំផ្នែកខាងលើនៃ Space -> ជ្រើសយក **"Embed this Space"**
- Copy ត្រង់ **Direct URL** (ឧទាហរណ៍៖ `https://yourname-vvc-relay.hf.space`)
- យក URL នោះទៅដាក់ក្នុងកម្មវិធី Vvc Remote (Settings -> Central Cloud Relay URL) ឬដាក់ក្នុង `app/config.py` ជាការស្រេច!
