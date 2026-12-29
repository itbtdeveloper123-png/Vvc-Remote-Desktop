/**
 * High-Performance Dual-Mode Streaming Engine (WebRTC P2P + Binary WebSocket Fallback)
 */

export class RemoteStreamSession {
  constructor({
    peerId,
    targetBaseUrl = '',
    sessionId,
    isRelay = false,
    relayUrl = '',
    directUrl = '',
    nativeWidth = 1920,
    nativeHeight = 1080,
    onTelemetry,
    onStatusChange,
    onFrameUpdate
  }) {
    this.peerId = peerId;
    this.targetBaseUrl = targetBaseUrl;
    this.sessionId = sessionId;
    this.isRelay = isRelay || targetBaseUrl === 'relay';
    this.relayUrl = (relayUrl || '').replace(/\/$/, '');
    this.directUrl = (directUrl || '').trim();
    this.nativeWidth = nativeWidth;
    this.nativeHeight = nativeHeight;

    this.onTelemetry = onTelemetry || (() => {});
    this.onStatusChange = onStatusChange || (() => {});
    this.onFrameUpdate = onFrameUpdate || (() => {});

    this.protocol = 'WebRTC';
    this.isConnected = false;

    // WebRTC references
    this.pc = null;
    this.dataChannel = null;

    // WebSocket fallback references
    this.ws = null;

    // Telemetry stats
    this.rtt = 0;
    this.fps = 0;
    this._frameCount = 0;
    this._lastFpsTime = performance.now();
    this._telemetryInterval = null;

    this.videoElement = null;
    this.canvasElement = null;
    this.canvasCtx = null;
    this._connectTimeout = null;
    this._isRenderingFrame = false;
    this._lastRenderStart = 0;
    this._userDisconnected = false;
  }

  attachElements(videoElem, canvasElem) {
    this.videoElement = videoElem;
    this.canvasElement = canvasElem;
    if (this.canvasElement) {
      this.canvasCtx = this.canvasElement.getContext('2d');
    }
  }

  async connect() {
    this.onStatusChange('connecting');
    const baseUrl = this.targetBaseUrl || window.location.origin;

    // Watchdog timer: if WebRTC takes longer than 7s (e.g. UDP blocked / Symmetric NAT), fall back to Cloud Relay Stream
    if (this._connectTimeout) clearTimeout(this._connectTimeout);
    this._connectTimeout = setTimeout(() => {
      if (!this.isConnected) {
        console.warn('[WebRTC] P2P ICE setup delayed (7s). Falling back to WebSocket Stream Bridge...');
        this._fallbackToWebSocket();
      }
    }, 7000);

    try {
      // 1. Fetch ICE servers from host or use Google & Cloudflare STUN + Metered TURN for WAN NAT Traversal
      let iceServers = [
        { urls: 'stun:stun.l.google.com:19302' },
        { urls: 'stun:stun1.l.google.com:19302' },
        { urls: 'stun:stun.cloudflare.com:3478' },
        { urls: 'stun:relay.metered.ca:80' },
        {
          urls: [
            'turn:relay.metered.ca:80',
            'turn:relay.metered.ca:443',
            'turn:relay.metered.ca:443?transport=tcp'
          ],
          username: 'openrelayproject',
          credential: 'openrelayproject'
        }
      ];
      try {
        const infoRes = await fetch('/api/info', {
          headers: { 'ngrok-skip-browser-warning': 'true' }
        });
        if (infoRes.ok) {
          const info = await infoRes.json();
          if (info.ice_servers && info.ice_servers.length > 0) iceServers = info.ice_servers;
          if (!this.relayUrl && info.cloud_relay_url) this.relayUrl = info.cloud_relay_url;
        }
      } catch (_) {}

      this.pc = new RTCPeerConnection({ iceServers });

      // 2. DataChannel for input events
      this.dataChannel = this.pc.createDataChannel('input', {
        ordered: false,
        maxRetransmits: 0
      });

      this.dataChannel.onopen = () => {
        if (this._connectTimeout) {
          clearTimeout(this._connectTimeout);
          this._connectTimeout = null;
        }
        this.isConnected = true;
        this.protocol = this.isRelay ? 'WebRTC (Cloud Relay P2P)' : 'WebRTC (Direct LAN)';
        this.onStatusChange('connected');
        this._startTelemetry();
      };

      this.dataChannel.onmessage = (e) => {
        try {
          const data = JSON.parse(e.data);
          if (data.type === 'pong') {
            this.rtt = Math.max(1, Math.round(performance.now() - data.clientTime));
            this._pushTelemetry();
          }
        } catch (_) {}
      };

      this.pc.ontrack = (event) => {
        if (this.videoElement && event.track.kind === 'video') {
          this.videoElement.srcObject = event.streams[0] || new MediaStream([event.track]);
          this.videoElement.play().catch((err) => console.warn('Video play error:', err));
          this._trackVideoFrames();
        }
      };

      this.pc.oniceconnectionstatechange = () => {
        const state = this.pc ? this.pc.iceConnectionState : '';
        console.log(`[WebRTC] ICE Connection State: ${state}`);
        if (state === 'failed') {
          console.warn('[WebRTC] ICE Connection failed. Initiating fallback...');
          this._fallbackToWebSocket();
        } else if (state === 'disconnected') {
          setTimeout(() => {
            if (this.pc && this.pc.iceConnectionState === 'disconnected' && !this.isConnected) {
              this.disconnect();
            }
          }, 4000);
        }
      };

      // 3. Create Offer
      this.pc.addTransceiver('video', { direction: 'recvonly' });
      const offer = await this.pc.createOffer();
      await this.pc.setLocalDescription(offer);

      // Wait for ICE gathering (STUN / TURN reflexive candidates)
      await new Promise((resolve) => {
        if (this.pc.iceGatheringState === 'complete') {
          resolve();
        } else {
          let resolved = false;
          const check = () => {
            if (!resolved && this.pc.iceGatheringState === 'complete') {
              resolved = true;
              this.pc.removeEventListener('icegatheringstatechange', check);
              resolve();
            }
          };
          this.pc.addEventListener('icegatheringstatechange', check);
          setTimeout(() => {
            if (!resolved) {
              resolved = true;
              this.pc.removeEventListener('icegatheringstatechange', check);
              resolve();
            }
          }, 3500); // 3.5s gathering ceiling for STUN candidates over WAN
        }
      });

      // 4. Negotiate with Host (Direct LAN HTTP or Global Cloud Relay)
      let answer;
      if (this.isRelay) {
        const relayRes = await fetch('/api/relay/webrtc-offer', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            target_peer_id: this.peerId,
            sdp: this.pc.localDescription.sdp,
            offer_type: this.pc.localDescription.type,
            session_id: this.sessionId
          })
        });
        if (!relayRes.ok) throw new Error('WebRTC Cloud Relay negotiation failed');
        answer = await relayRes.json();
      } else {
        const offerRes = await fetch(`${baseUrl}/api/webrtc/offer`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            sdp: this.pc.localDescription.sdp,
            type: this.pc.localDescription.type,
            session_id: this.sessionId
          })
        });
        if (!offerRes.ok) throw new Error('WebRTC signaling negotiation failed');
        answer = await offerRes.json();
      }

      if (!answer || !answer.sdp) {
        throw new Error(answer?.message || 'Invalid SDP answer received from host');
      }
      await this.pc.setRemoteDescription(new RTCSessionDescription(answer));

    } catch (err) {
      console.warn('[WebRTC] Failed to initialize:', err);
      this._fallbackToWebSocket();
    }
  }

  _fallbackToWebSocket(skipDirect = false) {
    if (this.ws) return;

    // 1-hop Direct P2P WebSocket (Tailscale/LAN) bypasses the Relay Server for lowest latency
    if (!skipDirect && this.directUrl && this.directUrl.startsWith('ws')) {
      this.protocol = 'Direct P2P (1-Hop)';
      console.log(`[Stream] Attempting Direct P2P WebSocket: ${this.directUrl}`);
      let settled = false;
      try {
        const dws = new WebSocket(this.directUrl);
        dws.binaryType = 'arraybuffer';
        this.ws = dws;

        const directTimer = setTimeout(() => {
          if (!settled) {
            settled = true;
            console.warn('[Stream] Direct P2P timed out, falling back to Relay...');
            try { dws.close(); } catch (_) {}
            this.ws = null;
            this._fallbackToWebSocket(true);
          }
        }, 1200);

        dws.onopen = () => {
          if (settled) return;
          settled = true;
          clearTimeout(directTimer);
          if (this._connectTimeout) {
            clearTimeout(this._connectTimeout);
            this._connectTimeout = null;
          }
          this.isConnected = true;
          this.onStatusChange('connected');
          this._startTelemetry();
        };

        dws.onmessage = (e) => this._handleWsMessage(e);

        dws.onclose = () => {
          clearTimeout(directTimer);
          if (!settled) {
            settled = true;
            this.ws = null;
            this._fallbackToWebSocket(true);
            return;
          }
          if (!this._userDisconnected && this.isConnected) {
            this.ws = null;
            setTimeout(() => {
              if (!this._userDisconnected) {
                this._fallbackToWebSocket(true);
              }
            }, 1500);
          } else {
            this.isConnected = false;
            this.onStatusChange('disconnected');
          }
        };

        dws.onerror = () => {
          if (!settled) {
            settled = true;
            clearTimeout(directTimer);
            try { dws.close(); } catch (_) {}
            this.ws = null;
            this._fallbackToWebSocket(true);
          }
        };
        return;
      } catch (_) {
        this.ws = null;
      }
    }

    this.protocol = this.isRelay ? 'WebSocket (Cloud Relay Stream)' : 'WebSocket (Direct LAN)';

    let wsUrl;
    if (this.isRelay) {
      let rUrl = this.relayUrl || 'http://100.83.24.34:8800';
      if (rUrl.startsWith('https://')) {
        rUrl = 'wss://' + rUrl.slice(8);
      } else if (rUrl.startsWith('http://')) {
        rUrl = 'ws://' + rUrl.slice(7);
      }
      wsUrl = `${rUrl.replace(/\/$/, '')}/ws/relay-stream/${encodeURIComponent(this.sessionId)}?role=client`;
    } else {
      const baseUrl = this.targetBaseUrl || window.location.origin;
      wsUrl = `${baseUrl.replace(/^http/, 'ws')}/ws/stream?session_id=${encodeURIComponent(this.sessionId)}`;
    }

    console.log(`[Stream] Connecting fallback WebSocket: ${wsUrl}`);
    try {
      this.ws = new WebSocket(wsUrl);
      this.ws.binaryType = 'arraybuffer';

      this.ws.onopen = () => {
        if (this._connectTimeout) {
          clearTimeout(this._connectTimeout);
          this._connectTimeout = null;
        }
        this.isConnected = true;
        this.onStatusChange('connected');
        this._startTelemetry();
      };

      this.ws.onmessage = (e) => this._handleWsMessage(e);

      this.ws.onclose = () => {
        if (!this._userDisconnected && this.isConnected) {
          console.warn('[Stream] WebSocket disconnected. Auto-reconnecting in 1.5s...');
          this.ws = null;
          setTimeout(() => {
            if (!this._userDisconnected) {
              this._fallbackToWebSocket(true);
            }
          }, 1500);
        } else {
          this.isConnected = false;
          this.onStatusChange('disconnected');
        }
      };

      this.ws.onerror = (err) => {
        console.warn('[Stream] WebSocket error:', err);
      };
    } catch (wsErr) {
      console.error('[Stream] Could not open WebSocket fallback:', wsErr);
      this.onStatusChange('disconnected');
    }
  }

  _handleWsMessage(e) {
        if (typeof e.data === 'string') {
          try {
            const msg = JSON.parse(e.data);
            if (msg.type === 'pong') {
              this.rtt = Math.max(1, Math.round(performance.now() - msg.clientTime));
              this._pushTelemetry();
            } else if (msg.type === 'init') {
              this.nativeWidth = msg.width || this.nativeWidth;
              this.nativeHeight = msg.height || this.nativeHeight;
            }
          } catch (_) {}
        } else if (e.data instanceof ArrayBuffer) {
          const view = new Uint8Array(e.data);
          if (!this.canvasCtx || view.length < 2) return;

          if (view[0] === 0x01) {
            // Full JPEG frame packet: [0x01] + [jpeg bytes]
            const now = performance.now();
            if (this._isRenderingFrame && (now - this._lastRenderStart < 120)) {
              return;
            }
            this._isRenderingFrame = true;
            this._lastRenderStart = now;
            const blob = new Blob([view.subarray(1)], { type: 'image/jpeg' });
            createImageBitmap(blob).then((bmp) => {
              try {
                if (this.canvasElement) {
                  if (this.canvasElement.width !== bmp.width || this.canvasElement.height !== bmp.height) {
                    this.canvasElement.width = bmp.width;
                    this.canvasElement.height = bmp.height;
                    this.nativeWidth = bmp.width;
                    this.nativeHeight = bmp.height;
                    this.onFrameUpdate(bmp.width, bmp.height);
                  }
                  this.canvasCtx.drawImage(bmp, 0, 0);
                  this._frameCount++;
                }
              } finally {
                bmp.close();
                this._isRenderingFrame = false;
              }
            }).catch(() => {
              this._isRenderingFrame = false;
            });
          } else if (view[0] === 0x02 && view.length >= 7) {
            // AnyDesk-style dirty-rect tile delta packet:
            // [0x02][u16 LE width][u16 LE height][u16 LE count] + count * [u16 x][u16 y][u16 w][u16 h][u32 len][jpeg]
            const dv = new DataView(e.data);
            const frameW = dv.getUint16(1, true);
            const frameH = dv.getUint16(3, true);
            const count = dv.getUint16(5, true);
            if (this.canvasElement && (this.canvasElement.width !== frameW || this.canvasElement.height !== frameH)) {
              this.canvasElement.width = frameW;
              this.canvasElement.height = frameH;
              this.nativeWidth = frameW;
              this.nativeHeight = frameH;
              this.onFrameUpdate(frameW, frameH);
            }

            let offset = 7;
            const tasks = [];
            for (let i = 0; i < count; i++) {
              if (offset + 12 > view.length) break;
              const x = dv.getUint16(offset, true);
              const y = dv.getUint16(offset + 2, true);
              const w = dv.getUint16(offset + 4, true);
              const h = dv.getUint16(offset + 6, true);
              const len = dv.getUint32(offset + 8, true);
              offset += 12;
              if (offset + len > view.length) break;
              const tileBytes = view.subarray(offset, offset + len);
              offset += len;
              const blob = new Blob([tileBytes], { type: 'image/jpeg' });
              tasks.push(
                createImageBitmap(blob).then((bmp) => ({ bmp, x, y, w, h })).catch(() => null)
              );
            }
            if (tasks.length > 0) {
              Promise.all(tasks).then((decoded) => {
                for (const item of decoded) {
                  if (!item) continue;
                  try {
                    this.canvasCtx.drawImage(item.bmp, item.x, item.y, item.w, item.h);
                  } finally {
                    item.bmp.close();
                  }
                }
                this._frameCount++;
              });
            }
          } else if (view[0] === 0x03 && view.length > 14 && typeof VideoDecoder !== 'undefined') {
            // H.264 Annex-B WebCodecs packet:
            // [0x03][u8 is_key][u16 LE w][u16 LE h][u64 LE ts_us][Annex-B H.264 bytes]
            const dv = new DataView(e.data);
            const isKey = dv.getUint8(1) === 1;
            const frameW = dv.getUint16(2, true);
            const frameH = dv.getUint16(4, true);
            const tsUs = Number(dv.getBigUint64(6, true));
            const nalBytes = view.subarray(14);

            if (!this._h264Decoder || this._h264Decoder.state === 'closed') {
              this._h264Configured = false;
              this._h264WaitingKey = true;
              this._h264Decoder = new VideoDecoder({
                output: (frame) => {
                  try {
                    if (this.canvasElement && this.canvasCtx) {
                      if (
                        this.canvasElement.width !== frame.displayWidth ||
                        this.canvasElement.height !== frame.displayHeight
                      ) {
                        this.canvasElement.width = frame.displayWidth;
                        this.canvasElement.height = frame.displayHeight;
                        this.nativeWidth = frame.displayWidth;
                        this.nativeHeight = frame.displayHeight;
                        this.onFrameUpdate(frame.displayWidth, frame.displayHeight);
                      }
                      this.canvasCtx.drawImage(frame, 0, 0);
                      this._frameCount++;
                    }
                  } finally {
                    frame.close();
                  }
                },
                error: (err) => {
                  console.warn('[WebCodecs H.264] Decoder error:', err);
                  this._h264Configured = false;
                  this._h264WaitingKey = true;
                }
              });
            }

            if (!this._h264Configured || this._h264W !== frameW || this._h264H !== frameH) {
              try {
                this._h264Decoder.configure({
                  codec: 'avc1.42E028',
                  codedWidth: frameW,
                  codedHeight: frameH,
                  optimizeForLatency: true
                });
                this._h264Configured = true;
                this._h264W = frameW;
                this._h264H = frameH;
                this._h264WaitingKey = true;
              } catch (cfgErr) {
                console.warn('[WebCodecs H.264] Configure failed:', cfgErr);
                return;
              }
            }

            if (this._h264WaitingKey && !isKey) {
              return;
            }
            if (isKey) {
              this._h264WaitingKey = false;
            }
            try {
              this._h264Decoder.decode(
                new EncodedVideoChunk({
                  type: isKey ? 'key' : 'delta',
                  timestamp: tsUs,
                  data: nalBytes
                })
              );
            } catch (decErr) {
              console.warn('[WebCodecs H.264] Decode chunk error:', decErr);
              this._h264WaitingKey = true;
            }
          }
        }
  }

  sendInput(eventObj) {
    const payload = JSON.stringify(eventObj);
    if (this.dataChannel && this.dataChannel.readyState === 'open') {
      this.dataChannel.send(payload);
    } else if (this.ws && this.ws.readyState === WebSocket.OPEN) {
      this.ws.send(payload);
    }
  }

  sendSpecialKey(keyName) {
    this.sendInput({
      type: 'special_key',
      key: keyName
    });
  }

  _trackVideoFrames() {
    if (!this.videoElement) return;
    if ('requestVideoFrameCallback' in this.videoElement) {
      const onFrame = () => {
        this._frameCount++;
        if (this.videoElement && this.isConnected) {
          try {
            this.videoElement.requestVideoFrameCallback(onFrame);
          } catch (_) {}
        }
      };
      try {
        this.videoElement.requestVideoFrameCallback(onFrame);
      } catch (_) {}
    }
  }

  _startTelemetry() {
    if (this._telemetryInterval) clearInterval(this._telemetryInterval);
    this._telemetryInterval = setInterval(() => {
      const now = performance.now();
      const deltaSec = (now - this._lastFpsTime) / 1000;
      if (deltaSec >= 1) {
        this.fps = Math.round(this._frameCount / deltaSec);
        this._frameCount = 0;
        this._lastFpsTime = now;
      }

      // WebRTC stats query as fallback for browsers without requestVideoFrameCallback
      if (this.pc && this.pc.connectionState === 'connected' && this.fps === 0) {
        this.pc.getStats().then((stats) => {
          stats.forEach((report) => {
            if (report.type === 'inbound-rtp' && report.kind === 'video') {
              if (report.framesPerSecond) {
                this.fps = Math.round(report.framesPerSecond);
              }
            }
          });
        }).catch(() => {});
      }

      // Ping
      const pingMsg = JSON.stringify({ type: 'ping', time: performance.now() });
      if (this.dataChannel && this.dataChannel.readyState === 'open') {
        this.dataChannel.send(pingMsg);
      } else if (this.ws && this.ws.readyState === WebSocket.OPEN) {
        this.ws.send(pingMsg);
      }

      this._pushTelemetry();
    }, 1000);
  }

  _pushTelemetry() {
    this.onTelemetry({
      protocol: this.protocol,
      latency: this.rtt,
      fps: this.fps,
      resolution: `${this.nativeWidth}x${this.nativeHeight}`
    });
  }

  disconnect() {
    this._userDisconnected = true;
    if (this._connectTimeout) {
      clearTimeout(this._connectTimeout);
      this._connectTimeout = null;
    }
    if (this._telemetryInterval) {
      clearInterval(this._telemetryInterval);
      this._telemetryInterval = null;
    }
    if (this.pc) {
      try { this.pc.close(); } catch (_) {}
      this.pc = null;
    }
    if (this.ws) {
      try { this.ws.close(); } catch (_) {}
      this.ws = null;
    }
    this.isConnected = false;
    this.onStatusChange('disconnected');
  }
}
