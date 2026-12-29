import React, { useState, useEffect, useCallback } from 'react';
import { X, RefreshCw, Monitor, Trash2, Edit3, Shield, Search } from 'lucide-react';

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
    <div className="modal-overlay" style={{ display: 'flex' }} onClick={onClose}>
      <div
        className="modal-card large"
        style={{ display: 'flex', flexDirection: 'column', maxHeight: '85vh', overflow: 'hidden' }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            paddingBottom: '14px',
            borderBottom: '1px solid var(--border-subtle)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
            <div
              style={{
                width: '38px',
                height: '38px',
                borderRadius: '10px',
                background: 'rgba(239, 68, 68, 0.15)',
                color: 'var(--crimson)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                flexShrink: 0,
              }}
            >
              <Shield size={20} />
            </div>
            <div>
              <h3 style={{ fontSize: '1.1rem', fontWeight: 700, color: '#fff', margin: 0 }}>
                Admin Fleet Control (គ្រប់គ្រងកុំព្យូទ័រទាំងអស់)
              </h3>
              <div style={{ fontSize: '0.78rem', color: 'var(--text-muted)', marginTop: '2px' }}>
                Online: <strong style={{ color: 'var(--emerald)' }}>{onlineCount}</strong> / Total: {devices.length}
              </div>
            </div>
          </div>

          <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
            <button
              type="button"
              className="btn-action"
              onClick={loadDevices}
              title="Refresh"
              style={{ padding: '7px 10px' }}
            >
              <RefreshCw size={15} style={{ animation: loading ? 'spin 0.8s linear infinite' : 'none' }} />
            </button>
            <button
              type="button"
              onClick={onClose}
              style={{
                background: 'none',
                border: 'none',
                color: 'var(--text-dim)',
                cursor: 'pointer',
                padding: '4px',
                display: 'flex',
                alignItems: 'center',
              }}
              title="Close"
            >
              <X size={20} />
            </button>
          </div>
        </div>

        {/* Search Toolbar */}
        <div style={{ padding: '14px 0', position: 'relative' }}>
          <Search
            size={15}
            style={{
              position: 'absolute',
              left: '14px',
              top: '50%',
              transform: 'translateY(-50%)',
              color: 'var(--text-dim)',
              pointerEvents: 'none',
            }}
          />
          <input
            type="text"
            className="input-field"
            placeholder="Search staff name, hostname, or Peer ID..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            style={{ width: '100%', paddingLeft: '38px', userSelect: 'text' }}
          />
        </div>

        {/* Device Grid */}
        <div
          style={{
            flex: 1,
            overflowY: 'auto',
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fill, minmax(245px, 1fr))',
            gap: '12px',
            paddingRight: '4px',
          }}
        >
          {filtered.length === 0 ? (
            <div style={{ gridColumn: '1 / -1', textAlign: 'center', color: 'var(--text-dim)', padding: '40px 20px' }}>
              No staff computers registered yet.
            </div>
          ) : (
            filtered.map((d) => {
              const title = d.alias || d.hostname || 'Staff Computer';
              return (
                <div
                  key={d.peer_id}
                  style={{
                    background: 'rgba(12, 16, 26, 0.85)',
                    border: `1px solid ${d.online ? 'rgba(16,185,129,0.4)' : 'var(--border-subtle)'}`,
                    borderRadius: '12px',
                    padding: '15px',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: '10px',
                  }}
                >
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: '8px' }}>
                    <div style={{ minWidth: 0 }}>
                      <div
                        style={{
                          fontWeight: 700,
                          fontSize: '0.92rem',
                          color: '#f8fafc',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                        title={title}
                      >
                        {title}
                      </div>
                      <div style={{ fontSize: '0.72rem', color: 'var(--text-dim)', marginTop: '2px' }}>
                        {d.ip || 'Unknown IP'}
                      </div>
                    </div>
                    <span
                      style={{
                        fontSize: '0.68rem',
                        fontWeight: 700,
                        padding: '3px 8px',
                        borderRadius: '99px',
                        background: d.online ? 'rgba(16,185,129,0.15)' : 'rgba(100,116,139,0.18)',
                        color: d.online ? 'var(--emerald)' : 'var(--text-muted)',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {d.online ? '● Online' : '○ Offline'}
                    </span>
                  </div>

                  <div
                    style={{
                      fontFamily: 'var(--font-mono)',
                      fontSize: '0.95rem',
                      fontWeight: 700,
                      color: 'var(--cyan)',
                      background: 'rgba(255,255,255,0.03)',
                      border: '1px solid var(--border-subtle)',
                      borderRadius: '8px',
                      padding: '8px 10px',
                    }}
                  >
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
                      style={{
                        flex: 1,
                        padding: '8px 10px',
                        fontSize: '0.8rem',
                        justifyContent: 'center',
                      }}
                    >
                      <Monitor size={14} />
                      <span>Remote</span>
                    </button>
                    <button type="button" className="btn-action" onClick={() => handleRename(d)} title="Rename">
                      <Edit3 size={14} />
                    </button>
                    <button type="button" className="btn-action" onClick={() => handleDelete(d)} title="Remove">
                      <Trash2 size={14} />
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
