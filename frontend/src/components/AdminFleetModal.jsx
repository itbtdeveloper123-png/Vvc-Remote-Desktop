import React, { useState, useEffect, useCallback } from 'react';
import { X, RefreshCw, Monitor, Trash2, Edit3, Shield } from 'lucide-react';

function fmtId(id) {
  const d = String(id || '').replace(/\D/g, '');
  if (d.length === 9) return `${d.slice(0, 3)} ${d.slice(3, 6)} ${d.slice(6, 9)}`;
  return d;
}

export function AdminFleetModal({ isOpen, onClose, onConnect, onToast }) {
  const [devices, setDevices] = useState([]);
  const [search, setSearch] = useState('');
  const [loading, setLoading] = useState(false);

  const loadDevices = useCallback(async () => {
    setLoading(true);
    try {
      const res = await fetch('/api/admin/devices');
      if (!res.ok) return;
      const data = await res.json();
      setDevices(data.devices || []);
    } catch (_) {}
    finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!isOpen) return;
    loadDevices();
    const t = setInterval(loadDevices, 5000);
    return () => clearInterval(t);
  }, [isOpen, loadDevices]);

  if (!isOpen) return null;

  const filtered = devices.filter((d) => {
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return (
      (d.alias || '').toLowerCase().includes(q) ||
      (d.hostname || '').toLowerCase().includes(q) ||
      (d.peer_id || '').includes(q.replace(/\s+/g, ''))
    );
  });

  const onlineCount = devices.filter((d) => d.online).length;

  const handleRename = async (d) => {
    const alias = window.prompt(`Rename ${fmtId(d.peer_id)}:`, d.alias || d.hostname || '');
    if (alias === null) return;
    await fetch(`/api/admin/devices/${d.peer_id}/alias`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ alias }),
    });
    if (onToast) onToast('Device name updated', 'success');
    loadDevices();
  };

  const handleDelete = async (d) => {
    if (!window.confirm(`Remove ${fmtId(d.peer_id)} from list?`)) return;
    await fetch(`/api/admin/devices/${d.peer_id}`, { method: 'DELETE' });
    loadDevices();
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-container"
        style={{ maxWidth: '820px', width: '92vw', maxHeight: '85vh', display: 'flex', flexDirection: 'column' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <div style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
            <div className="card-title-icon">
              <Shield size={18} />
            </div>
            <div>
              <h3 style={{ margin: 0, fontSize: '17px' }}>Admin Fleet Control (គ្រប់គ្រងកុំព្យូទ័រទាំងអស់)</h3>
              <div style={{ fontSize: '12px', color: '#94a3b8' }}>
                Online: <strong style={{ color: '#10b981' }}>{onlineCount}</strong> / Total: {devices.length}
              </div>
            </div>
          </div>
          <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
            <button type="button" className="btn-action" onClick={loadDevices} title="Refresh">
              <RefreshCw size={14} style={{ animation: loading ? 'spin 0.8s linear infinite' : 'none' }} />
            </button>
            <button type="button" className="btn-action" onClick={onClose}>
              <X size={16} />
            </button>
          </div>
        </div>

        <div style={{ padding: '14px 20px 0' }}>
          <input
            type="text"
            className="input-field"
            placeholder="Search staff name, hostname, or Peer ID..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            style={{ width: '100%', userSelect: 'text' }}
          />
        </div>

        <div style={{ padding: '16px 20px', overflowY: 'auto', display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(240px, 1fr))', gap: '12px' }}>
          {filtered.length === 0 ? (
            <div style={{ gridColumn: '1 / -1', textAlign: 'center', color: '#64748b', padding: '32px' }}>
              No staff computers registered yet.
            </div>
          ) : (
            filtered.map((d) => {
              const title = d.alias || d.hostname || 'Staff Computer';
              return (
                <div
                  key={d.peer_id}
                  style={{
                    background: '#0c101a',
                    border: `1px solid ${d.online ? 'rgba(16,185,129,0.4)' : 'rgba(255,255,255,0.08)'}`,
                    borderRadius: '12px',
                    padding: '14px',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: '10px',
                  }}
                >
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: '8px' }}>
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontWeight: 700, fontSize: '14px', color: '#f8fafc', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {title}
                      </div>
                      <div style={{ fontSize: '11px', color: '#64748b' }}>
                        {d.ip || 'Unknown IP'}
                      </div>
                    </div>
                    <span
                      style={{
                        fontSize: '10.5px',
                        fontWeight: 700,
                        padding: '2px 8px',
                        borderRadius: '99px',
                        background: d.online ? 'rgba(16,185,129,0.15)' : 'rgba(100,116,139,0.18)',
                        color: d.online ? '#10b981' : '#94a3b8',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {d.online ? '● Online' : '○ Offline'}
                    </span>
                  </div>

                  <div style={{ fontFamily: 'monospace', fontSize: '15px', fontWeight: 700, color: '#06b6d4' }}>
                    {fmtId(d.peer_id)}
                  </div>

                  <div style={{ display: 'flex', gap: '6px' }}>
                    <button
                      type="button"
                      className="btn-primary"
                      disabled={!d.online}
                      onClick={() => {
                        onConnect(d.peer_id, '', 'Global Cloud Relay');
                        onClose();
                      }}
                      style={{ flex: 1, padding: '7px 10px', fontSize: '12px', justifyContent: 'center' }}
                    >
                      <Monitor size={13} />
                      <span>Remote</span>
                    </button>
                    <button type="button" className="btn-action" onClick={() => handleRename(d)} title="Rename">
                      <Edit3 size={13} />
                    </button>
                    <button type="button" className="btn-action" onClick={() => handleDelete(d)} title="Remove">
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
