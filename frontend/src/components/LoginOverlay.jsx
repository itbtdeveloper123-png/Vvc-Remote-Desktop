import React, { useState } from 'react';
import { User, Shield, ArrowRight, Loader2 } from 'lucide-react';

export function LoginOverlay({ onLoggedIn }) {
  const [mode, setMode] = useState('user'); // 'user' | 'admin'
  const [userName, setUserName] = useState('');
  const [adminUser, setAdminUser] = useState('superadmin');
  const [adminPass, setAdminPass] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');

  const handleUserSubmit = async (e) => {
    e.preventDefault();
    const clean = userName.trim();
    if (!clean) {
      setError('សូមបញ្ចូលឈ្មោះគណនី (Please enter your account name)');
      return;
    }
    setLoading(true);
    setError('');
    try {
      const res = await fetch('/api/auth/user', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: clean }),
      });
      const data = await res.json();
      if (!res.ok || !data.success) {
        setError(data?.message || 'Failed to save account name.');
        return;
      }
      onLoggedIn({ account_name: data.account_name, role: 'user' });
    } catch (_) {
      setError('Cannot connect to local app service.');
    } finally {
      setLoading(false);
    }
  };

  const handleAdminSubmit = async (e) => {
    e.preventDefault();
    setLoading(true);
    setError('');
    try {
      const res = await fetch('/api/auth/admin', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          username: adminUser.trim(),
          password: adminPass,
        }),
      });
      const data = await res.json();
      if (!res.ok || !data.success) {
        setError(data?.message || 'Invalid admin username or password.');
        return;
      }
      onLoggedIn({ account_name: data.account_name, role: 'admin' });
    } catch (_) {
      setError('Cannot reach Relay Server for admin login.');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 10000,
        background:
          'radial-gradient(circle at top left, rgba(239,68,68,0.16), transparent 45%), radial-gradient(circle at bottom right, rgba(6,182,212,0.14), transparent 45%), #07090e',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        padding: '20px',
      }}
    >
      <div
        style={{
          width: '100%',
          maxWidth: '420px',
          background: 'rgba(19, 25, 39, 0.94)',
          border: '1px solid rgba(255, 255, 255, 0.09)',
          borderRadius: '20px',
          padding: '30px',
          boxShadow: '0 24px 70px rgba(0, 0, 0, 0.6)',
          backdropFilter: 'blur(20px)',
        }}
      >
        {/* Logo & Header */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px', marginBottom: '22px' }}>
          <div
            style={{
              width: '48px',
              height: '48px',
              borderRadius: '12px',
              background: '#fff',
              padding: '4px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              flexShrink: 0,
            }}
          >
            <img
              src="/icon.png"
              alt="Vvc Remote"
              style={{ width: '100%', height: '100%', objectFit: 'contain' }}
            />
          </div>
          <div>
            <h1 style={{ fontSize: '20px', fontWeight: 800, color: '#f8fafc', margin: 0 }}>
              Vvc <span style={{ color: '#ef4444' }}>Remote</span>
            </h1>
            <p style={{ fontSize: '12px', color: '#94a3b8', margin: 0 }}>
              Sign in or create your computer account
            </p>
          </div>
        </div>

        {/* Mode Switch Tabs */}
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: '1fr 1fr',
            gap: '6px',
            background: '#0c101a',
            border: '1px solid rgba(255,255,255,0.08)',
            borderRadius: '12px',
            padding: '5px',
            marginBottom: '20px',
          }}
        >
          <button
            type="button"
            onClick={() => {
              setMode('user');
              setError('');
            }}
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              gap: '7px',
              padding: '9px',
              borderRadius: '9px',
              border: 'none',
              cursor: 'pointer',
              fontSize: '13px',
              fontWeight: 600,
              background: mode === 'user' ? '#ef4444' : 'transparent',
              color: mode === 'user' ? '#fff' : '#94a3b8',
            }}
          >
            <User size={15} />
            <span>User Account</span>
          </button>

          <button
            type="button"
            onClick={() => {
              setMode('admin');
              setError('');
            }}
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              gap: '7px',
              padding: '9px',
              borderRadius: '9px',
              border: 'none',
              cursor: 'pointer',
              fontSize: '13px',
              fontWeight: 600,
              background: mode === 'admin' ? '#ef4444' : 'transparent',
              color: mode === 'admin' ? '#fff' : '#94a3b8',
            }}
          >
            <Shield size={15} />
            <span>Admin Login</span>
          </button>
        </div>

        {mode === 'user' ? (
          <form onSubmit={handleUserSubmit} style={{ display: 'flex', flexDirection: 'column', gap: '14px' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '11px',
                  fontWeight: 700,
                  color: '#94a3b8',
                  textTransform: 'uppercase',
                  letterSpacing: '0.05em',
                  marginBottom: '7px',
                }}
              >
                Account Name (ឈ្មោះគណនី — មិនបាច់ដាក់ Password)
              </label>
              <input
                type="text"
                className="input-field"
                placeholder="e.g. Sokha - Accounting"
                value={userName}
                onChange={(e) => setUserName(e.target.value)}
                autoFocus
                style={{ width: '100%', userSelect: 'text' }}
              />
            </div>

            {error && (
              <div style={{ color: '#f87171', fontSize: '12.5px' }}>{error}</div>
            )}

            <button
              type="submit"
              className="btn-primary"
              disabled={loading}
              style={{ width: '100%', justifyContent: 'center', padding: '12px' }}
            >
              {loading ? <Loader2 size={16} /> : <ArrowRight size={16} />}
              <span>{loading ? 'Saving...' : 'Create & Enter'}</span>
            </button>
          </form>
        ) : (
          <form onSubmit={handleAdminSubmit} style={{ display: 'flex', flexDirection: 'column', gap: '14px' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '11px',
                  fontWeight: 700,
                  color: '#94a3b8',
                  textTransform: 'uppercase',
                  letterSpacing: '0.05em',
                  marginBottom: '7px',
                }}
              >
                Admin Username
              </label>
              <input
                type="text"
                className="input-field"
                placeholder="superadmin"
                value={adminUser}
                onChange={(e) => setAdminUser(e.target.value)}
                autoComplete="username"
                style={{ width: '100%', userSelect: 'text' }}
              />
            </div>

            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '11px',
                  fontWeight: 700,
                  color: '#94a3b8',
                  textTransform: 'uppercase',
                  letterSpacing: '0.05em',
                  marginBottom: '7px',
                }}
              >
                Admin Password
              </label>
              <input
                type="password"
                className="input-field"
                placeholder="Enter admin password"
                value={adminPass}
                onChange={(e) => setAdminPass(e.target.value)}
                autoComplete="current-password"
                autoFocus
                style={{ width: '100%', userSelect: 'text' }}
              />
            </div>

            {error && (
              <div style={{ color: '#f87171', fontSize: '12.5px' }}>{error}</div>
            )}

            <button
              type="submit"
              className="btn-primary"
              disabled={loading}
              style={{ width: '100%', justifyContent: 'center', padding: '12px' }}
            >
              {loading ? <Loader2 size={16} /> : <Shield size={16} />}
              <span>{loading ? 'Signing in...' : 'Sign In as Admin'}</span>
            </button>
          </form>
        )}
      </div>
    </div>
  );
}
