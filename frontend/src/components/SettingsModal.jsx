import React, { useState, useEffect } from 'react';
import { Settings, X, Power, ShieldCheck, Mouse, Keyboard, Sliders, Check, Globe, RefreshCw } from 'lucide-react';
import { fetchRelaySettings, updateRelayUrl } from '../services/api';

export function SettingsModal({
  isOpen,
  onClose,
  hostInfo,
  onUpdatePermissions,
  onUpdateAutostart,
  onUpdateAutoAccept,
  onToast
}) {
  const [fps, setFps] = useState(() => localStorage.getItem('vvc_display_fps') || (hostInfo?.target_fps ? String(hostInfo.target_fps) : '30'));
  const [relayUrl, setRelayUrl] = useState(() => localStorage.getItem('vvc_relay_url') || hostInfo?.cloud_relay_url || 'https://vvc.alwaysdata.net');
  const [relayConnected, setRelayConnected] = useState(hostInfo?.cloud_relay_connected ?? false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (isOpen) {
      fetchRelaySettings().then((data) => {
        if (data && data.relay_url) {
          setRelayUrl(data.relay_url);
          setRelayConnected(data.connected);
        }
      }).catch(() => {});
    }
  }, [isOpen]);

  if (!isOpen) return null;

  const allowMouse = hostInfo?.allow_mouse ?? true;
  const allowKeyboard = hostInfo?.allow_keyboard ?? true;
  const autostart = hostInfo?.autostart ?? true;
  const autoAccept = hostInfo?.auto_accept ?? true;

  const handleSave = async () => {
    const trimmed = relayUrl.trim();
    localStorage.setItem('vvc_relay_url', trimmed);
    localStorage.setItem('vvc_display_fps', fps);
    setSaving(true);
    try {
      await updateRelayUrl(trimmed);
      try {
        await fetch('/api/settings/display', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ fps: parseInt(fps, 10) })
        });
      } catch (_) {}
      if (onToast) onToast('Settings updated and reconnected', 'success');
    } catch (_) {
      if (onToast) onToast('Settings saved to browser', 'info');
    } finally {
      setSaving(false);
      onClose();
    }
  };

  return (
    <div className="modal-overlay" style={{ display: 'flex' }}>
      <div className="modal-card" style={{ maxWidth: '520px' }}>
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', paddingBottom: '14px', borderBottom: '1px solid var(--border-subtle)' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
            <div style={{
              width: '36px',
              height: '36px',
              borderRadius: '8px',
              background: 'rgba(239, 68, 68, 0.15)',
              color: 'var(--crimson)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center'
            }}>
              <Settings size={20} />
            </div>
            <div>
              <h3 style={{ fontSize: '1.1rem', fontWeight: 700, color: '#fff' }}>
                Application Settings (ការកំណត់)
              </h3>
              <div style={{ fontSize: '0.76rem', color: 'var(--text-dim)' }}>
                Configure host access, startup, and streaming preferences
              </div>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            style={{ background: 'none', border: 'none', color: 'var(--text-dim)', cursor: 'pointer', padding: 4 }}
          >
            <X size={20} />
          </button>
        </div>

        {/* Content */}
        <div style={{ display: 'flex', flexDirection: 'column', gap: '16px', maxHeight: '60vh', overflowY: 'auto' }}>
          {/* Access & Authorization */}
          <div>
            <div className="nav-section-title" style={{ paddingLeft: 0, paddingBottom: '8px' }}>
              Access & Authorization (ការអនុញ្ញាត)
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
              <div className="switch-row">
                <div className="switch-label-group">
                  <ShieldCheck size={16} className="switch-icon" />
                  <div>
                    <span className="switch-title">Direct Auto-Accept (បើកទទួលស្វ័យប្រវត្តិ)</span>
                    <div style={{ fontSize: '0.72rem', color: 'var(--text-dim)' }}>
                      Connect unattended without showing manual prompt dialog
                    </div>
                  </div>
                </div>
                <label className="toggle-switch">
                  <input
                    type="checkbox"
                    checked={autoAccept}
                    onChange={(e) => onUpdateAutoAccept(e.target.checked)}
                  />
                  <span className="toggle-slider" />
                </label>
              </div>

              <div className="switch-row">
                <div className="switch-label-group">
                  <Power size={16} className="switch-icon" />
                  <div>
                    <span className="switch-title">Start with Windows (Silent Boot)</span>
                    <div style={{ fontSize: '0.72rem', color: 'var(--text-dim)' }}>
                      Run host background service automatically on system boot
                    </div>
                  </div>
                </div>
                <label className="toggle-switch">
                  <input
                    type="checkbox"
                    checked={autostart}
                    onChange={(e) => onUpdateAutostart(e.target.checked)}
                  />
                  <span className="toggle-slider" />
                </label>
              </div>
            </div>
          </div>

          {/* Default Control Permissions */}
          <div>
            <div className="nav-section-title" style={{ paddingLeft: 0, paddingBottom: '8px' }}>
              Default Host Permissions (សិទ្ធិគ្រប់គ្រង)
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
              <div className="switch-row">
                <div className="switch-label-group">
                  <Mouse size={16} className="switch-icon" />
                  <span className="switch-title">Allow Remote Mouse Control</span>
                </div>
                <label className="toggle-switch">
                  <input
                    type="checkbox"
                    checked={allowMouse}
                    onChange={(e) => onUpdatePermissions(e.target.checked, allowKeyboard)}
                  />
                  <span className="toggle-slider" />
                </label>
              </div>

              <div className="switch-row">
                <div className="switch-label-group">
                  <Keyboard size={16} className="switch-icon" />
                  <span className="switch-title">Allow Remote Keyboard Input</span>
                </div>
                <label className="toggle-switch">
                  <input
                    type="checkbox"
                    checked={allowKeyboard}
                    onChange={(e) => onUpdatePermissions(allowMouse, e.target.checked)}
                  />
                  <span className="toggle-slider" />
                </label>
              </div>
            </div>
          </div>

          {/* Global Signaling & Relay Server */}
          <div>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', paddingBottom: '8px' }}>
              <div className="nav-section-title" style={{ paddingLeft: 0, paddingBottom: 0 }}>
                Global Signaling Server (ម៉ាស៊ីនមេកណ្តាល)
              </div>
              <span style={{
                fontSize: '0.72rem',
                padding: '2px 8px',
                borderRadius: '4px',
                background: relayConnected ? 'rgba(16, 185, 129, 0.15)' : 'rgba(239, 68, 68, 0.15)',
                color: relayConnected ? 'var(--emerald)' : 'var(--crimson)',
                fontWeight: 600
              }}>
                {relayConnected ? '● Online & Connected' : '○ Standby'}
              </span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
              <div style={{ position: 'relative' }}>
                <Globe size={15} style={{ position: 'absolute', left: '12px', top: '50%', transform: 'translateY(-50%)', color: 'var(--text-dim)' }} />
                <input
                  type="text"
                  className="input-field"
                  placeholder="e.g. https://vvc.alwaysdata.net"
                  value={relayUrl}
                  onChange={(e) => setRelayUrl(e.target.value)}
                  style={{ paddingLeft: '36px', fontSize: '0.86rem' }}
                />
              </div>
              {/* Quick Presets */}
              <div style={{ display: 'flex', gap: '6px', flexWrap: 'wrap' }}>
                <button
                  type="button"
                  onClick={() => setRelayUrl('https://vvc.alwaysdata.net')}
                  style={{
                    fontSize: '0.72rem',
                    padding: '3px 8px',
                    borderRadius: '4px',
                    border: '1px solid var(--border-subtle)',
                    background: relayUrl === 'https://vvc.alwaysdata.net' ? 'rgba(239, 68, 68, 0.2)' : 'rgba(255, 255, 255, 0.05)',
                    color: relayUrl === 'https://vvc.alwaysdata.net' ? '#fff' : 'var(--text-dim)',
                    cursor: 'pointer'
                  }}
                >
                  ⚡ Alwaysdata (24/7 Cloud)
                </button>
                <button
                  type="button"
                  onClick={() => setRelayUrl('https://uncombable-tari-brawly.ngrok-free.dev')}
                  style={{
                    fontSize: '0.72rem',
                    padding: '3px 8px',
                    borderRadius: '4px',
                    border: '1px solid var(--border-subtle)',
                    background: relayUrl === 'https://uncombable-tari-brawly.ngrok-free.dev' ? 'rgba(239, 68, 68, 0.2)' : 'rgba(255, 255, 255, 0.05)',
                    color: relayUrl === 'https://uncombable-tari-brawly.ngrok-free.dev' ? '#fff' : 'var(--text-dim)',
                    cursor: 'pointer'
                  }}
                >
                  🚀 ngrok Dedicated
                </button>
              </div>
              <div style={{ fontSize: '0.72rem', color: 'var(--text-dim)' }}>
                Enables remote desktop access globally across different WiFi networks, 4G/5G, and NAT firewalls.
              </div>
            </div>
          </div>

          {/* Display & Quality */}
          <div>
            <div className="nav-section-title" style={{ paddingLeft: 0, paddingBottom: '8px' }}>
              Display & Framerate (កម្រិតរូបភាព)
            </div>
            <div style={{ display: 'flex', gap: '10px' }}>
              {['15', '30', '60'].map((val) => (
                <button
                  key={val}
                  type="button"
                  onClick={() => setFps(val)}
                  className="btn-action"
                  style={{
                    flex: 1,
                    justifyContent: 'center',
                    padding: '8px',
                    borderColor: fps === val ? 'var(--crimson)' : 'var(--border-subtle)',
                    background: fps === val ? 'rgba(239, 68, 68, 0.15)' : 'rgba(255, 255, 255, 0.03)',
                    color: fps === val ? '#fff' : 'var(--text-muted)'
                  }}
                >
                  <Sliders size={14} />
                  <span>{val} FPS {val === '60' ? '(Pro)' : val === '30' ? '(Balanced)' : '(Low-data)'}</span>
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Footer */}
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: '10px', paddingTop: '10px', borderTop: '1px solid var(--border-subtle)' }}>
          <button type="button" className="btn-action" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn-primary" onClick={handleSave} style={{ padding: '8px 20px', fontSize: '0.88rem' }}>
            <Check size={16} />
            <span>Save Settings</span>
          </button>
        </div>
      </div>
    </div>
  );
}
