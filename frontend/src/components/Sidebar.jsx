import React from 'react';
import {
  Monitor, BookOpen, Folder, FileText, Video,
  Activity, Settings, Laptop, Shield, LogOut
} from 'lucide-react';

export function Sidebar({
  activeNav = 'remote',
  onSelectNav,
  hostInfo,
  isRecording = false,
  onToggleRecording,
  authUser = null,
  onLogout
}) {
  const hostname = hostInfo?.hostname || 'Windows PC';
  const localIp = hostInfo?.local_ip || '127.0.0.1';

  return (
    <aside className="app-sidebar">
      {/* Top Navigation Links */}
      <div className="sidebar-nav">
        <div className="nav-section-title">Main Navigation</div>

        <button
          type="button"
          className={`sidebar-item ${activeNav === 'remote' ? 'active' : ''}`}
          onClick={() => onSelectNav('remote')}
        >
          <Monitor size={17} />
          <span>Remote Desk</span>
          {activeNav === 'remote' && <span className="nav-active-pill" />}
        </button>

        <button
          type="button"
          className={`sidebar-item ${activeNav === 'addressbook' ? 'active' : ''}`}
          onClick={() => onSelectNav('addressbook')}
        >
          <BookOpen size={17} />
          <span>Address Book</span>
          {activeNav === 'addressbook' && <span className="nav-active-pill" />}
        </button>

        <button
          type="button"
          className={`sidebar-item ${activeNav === 'files' ? 'active' : ''}`}
          onClick={() => onSelectNav('files')}
        >
          <Folder size={17} />
          <span>File Transfer</span>
        </button>

        <div className="nav-section-title" style={{ marginTop: '12px' }}>Tools & System</div>

        <button
          type="button"
          className={`sidebar-item ${activeNav === 'logs' ? 'active' : ''}`}
          onClick={() => onSelectNav('logs')}
        >
          <FileText size={17} />
          <span>Session Logs</span>
        </button>

        <button
          type="button"
          className={`sidebar-item ${isRecording ? 'active' : ''}`}
          onClick={onToggleRecording}
          style={isRecording ? { borderColor: 'var(--crimson)', color: '#f87171' } : {}}
        >
          <Video size={17} style={isRecording ? { color: 'var(--crimson)', animation: 'pulse 1s infinite' } : {}} />
          <span>{isRecording ? 'Recording (REC)' : 'Screen Record'}</span>
          {isRecording && <span className="nav-active-pill" />}
        </button>

        <button
          type="button"
          className={`sidebar-item ${activeNav === 'diagnostics' ? 'active' : ''}`}
          onClick={() => onSelectNav('diagnostics')}
        >
          <Activity size={17} />
          <span>Diagnostics</span>
        </button>

        <button
          type="button"
          className={`sidebar-item ${activeNav === 'settings' ? 'active' : ''}`}
          onClick={() => onSelectNav('settings')}
        >
          <Settings size={17} />
          <span>Settings</span>
        </button>

        {authUser?.role === 'admin' && (
          <button
            type="button"
            className={`sidebar-item ${activeNav === 'adminfleet' ? 'active' : ''}`}
            onClick={() => onSelectNav('adminfleet')}
            style={{ borderColor: 'rgba(239,68,68,0.45)', color: '#fca5a5', marginTop: '6px' }}
          >
            <Shield size={17} />
            <span>Admin Fleet</span>
          </button>
        )}
      </div>

      {/* Bottom Host Mini Profile */}
      <div className="sidebar-host-profile" style={{ justifyContent: 'space-between' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '10px', minWidth: 0 }}>
          <div className="host-avatar">
            <Laptop size={16} />
            <span className="avatar-online-dot" />
          </div>
          <div className="host-profile-details" style={{ minWidth: 0 }}>
            <div className="profile-name" title={authUser?.account_name || hostname}>
              {authUser?.account_name || hostname}
            </div>
            <div className="profile-meta">
              {authUser?.role === 'admin' ? 'Admin' : localIp}
            </div>
          </div>
        </div>
        {onLogout && (
          <button
            type="button"
            onClick={onLogout}
            title="Switch Account / Logout"
            style={{
              background: 'none',
              border: 'none',
              color: '#94a3b8',
              cursor: 'pointer',
              padding: '4px',
              display: 'flex',
              alignItems: 'center',
            }}
          >
            <LogOut size={15} />
          </button>
        )}
      </div>
    </aside>
  );
}
