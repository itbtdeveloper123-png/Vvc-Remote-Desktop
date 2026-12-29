import React, { useEffect, useRef, useState, useCallback } from 'react';
import {
  Home, Maximize2, Minimize2, Folder, Sun,
  Radio, Activity, Wifi, XOctagon, KeyRound, LayoutGrid,
  MousePointer, MousePointer2, Crosshair
} from 'lucide-react';
import { RemoteStreamSession } from '../services/webrtc.js';
import { RemoteInputHandler } from '../services/input.js';
import { wakeRemoteScreen } from '../services/api.js';

export function RemoteViewer({
  session, // { id, peerId, targetBaseUrl, sessionId, alias }
  onReturnToDashboard,
  onDisconnect,
  onOpenFileExplorer,
  onToast
}) {
  const containerRef = useRef(null);
  const videoRef = useRef(null);
  const canvasRef = useRef(null);

  const streamSessionRef = useRef(null);
  const inputHandlerRef = useRef(null);

  const [status, setStatus] = useState('connecting'); // 'connecting' | 'connected' | 'disconnected'
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [cursorMode, setCursorMode] = useState('smooth'); // 'smooth' | 'remote_only' | 'dot'
  const [telemetry, setTelemetry] = useState({
    protocol: 'WebRTC',
    latency: 0,
    fps: 0,
    resolution: '1920x1080'
  });

  // Handle Fullscreen state tracking
  useEffect(() => {
    const handleFullscreenChange = () => {
      setIsFullscreen(!!document.fullscreenElement);
    };
    document.addEventListener('fullscreenchange', handleFullscreenChange);
    return () => document.removeEventListener('fullscreenchange', handleFullscreenChange);
  }, []);

  const toggleFullscreen = () => {
    if (!document.fullscreenElement) {
      containerRef.current?.requestFullscreen?.().catch((err) => {
        console.warn('Fullscreen request failed:', err);
      });
    } else {
      document.exitFullscreen?.().catch(() => {});
    }
  };

  // Initialize WebRTC / WebSocket Stream Session
  useEffect(() => {
    if (!session) return;

    const stream = new RemoteStreamSession({
      peerId: session.peerId,
      targetBaseUrl: session.targetBaseUrl || '',
      sessionId: session.sessionId || session.id,
      isRelay: !!session.isRelay || session.targetBaseUrl === 'relay',
      relayUrl: session.relayUrl || localStorage.getItem('vvc_relay_url') || '',
      directUrl: session.directUrl || '',
      onTelemetry: (stats) => {
        setTelemetry((prev) => ({ ...prev, ...stats }));
        if (stats.protocol && stats.protocol.includes('WebSocket')) {
          if (canvasRef.current) {
            inputHandlerRef.current?.setDisplayElement(canvasRef.current);
          }
        }
      },
      onFrameUpdate: (w, h) => {
        if (canvasRef.current) {
          inputHandlerRef.current?.setNativeResolution(w, h);
          inputHandlerRef.current?.setDisplayElement(canvasRef.current);
          setTelemetry((prev) => ({ ...prev, resolution: `${w}x${h}` }));
        }
      },
      onStatusChange: (newStatus) => {
        setStatus(newStatus);
        if (newStatus === 'connected') {
          inputHandlerRef.current?.start();
          // Notify host of cursor rendering mode
          stream.sendInput({
            type: 'set_cursor_mode',
            capture_cursor: cursorMode !== 'smooth'
          });
        } else if (newStatus === 'disconnected') {
          inputHandlerRef.current?.stop();
        }
      }
    });

    streamSessionRef.current = stream;
    stream.attachElements(videoRef.current, canvasRef.current);

    // Initialize Input Handler
    const inputHandler = new RemoteInputHandler(containerRef.current, (eventObj) => {
      stream.sendInput(eventObj);
    }, videoRef.current);
    inputHandlerRef.current = inputHandler;

    // Connect stream
    stream.connect();

    return () => {
      inputHandler.destroy();
      stream.disconnect();
    };
  }, [session]);

  const handleVideoLoadedMetadata = () => {
    if (videoRef.current) {
      const w = videoRef.current.videoWidth;
      const h = videoRef.current.videoHeight;
      if (w && h && w > 0 && h > 0) {
        inputHandlerRef.current?.setNativeResolution(w, h);
        inputHandlerRef.current?.setDisplayElement(videoRef.current);
        setTelemetry((prev) => ({ ...prev, resolution: `${w}x${h}` }));
      }
    }
  };

  const getCursorStyle = useCallback(() => {
    if (cursorMode === 'remote_only') return 'none';
    if (cursorMode === 'dot') return 'crosshair';
    return 'default';
  }, [cursorMode]);

  const handleToggleCursorMode = () => {
    setCursorMode((prev) => {
      let nextMode;
      let label;
      if (prev === 'smooth') {
        nextMode = 'remote_only';
        label = 'Single Remote Cursor (បង្ហាញតែ Cursor ម៉ាស៊ីនម្ខាងទៀត)';
        streamSessionRef.current?.sendInput({ type: 'set_cursor_mode', capture_cursor: true });
      } else if (prev === 'remote_only') {
        nextMode = 'dot';
        label = 'Aiming Crosshair (ចំណុចជំនួយ)';
        streamSessionRef.current?.sendInput({ type: 'set_cursor_mode', capture_cursor: true });
      } else {
        nextMode = 'smooth';
        label = 'Ultra-Smooth 0ms Hardware Cursor (រលូន & លឿនបំផុត - 0ms)';
        streamSessionRef.current?.sendInput({ type: 'set_cursor_mode', capture_cursor: false });
      }
      if (onToast) onToast(`Cursor Mode: ${label}`, 'info');
      return nextMode;
    });
  };

  const handleWakeScreen = async () => {
    try {
      await wakeRemoteScreen(session.targetBaseUrl || '', session.sessionId || session.id);
      if (onToast) onToast('Wake signal sent to remote display', 'info');
    } catch (_) {
      if (onToast) onToast('Failed to wake screen', 'error');
    }
  };

  const handleSendCtrlAltDel = () => {
    if (streamSessionRef.current) {
      streamSessionRef.current.sendSpecialKey('ctrl_alt_del');
      if (onToast) onToast('Sent Ctrl+Alt+Del shortcut', 'info');
    }
  };

  const handleSendWinKey = () => {
    if (streamSessionRef.current) {
      streamSessionRef.current.sendSpecialKey('win');
      if (onToast) onToast('Sent Windows Key', 'info');
    }
  };

  const latencyColor = telemetry.latency < 40 ? 'var(--emerald)' : telemetry.latency < 100 ? 'var(--amber)' : 'var(--crimson)';

  const handleExitSession = () => {
    if (onDisconnect && session?.id) {
      onDisconnect(session.id);
    } else if (onReturnToDashboard) {
      onReturnToDashboard();
    }
  };

  return (
    <div
      ref={containerRef}
      className="remote-viewport-container"
      tabIndex={0}
      style={{ outline: 'none', cursor: getCursorStyle() }}
    >
      {/* Video display for WebRTC */}
      <video
        ref={videoRef}
        className="remote-display-element"
        autoPlay
        playsInline
        muted
        onLoadedMetadata={handleVideoLoadedMetadata}
        onResize={handleVideoLoadedMetadata}
        style={{
          display: telemetry.protocol.includes('WebRTC') ? 'block' : 'none',
          cursor: getCursorStyle()
        }}
      />

      {/* Canvas display for WebSocket Fallback */}
      <canvas
        ref={canvasRef}
        className="remote-display-element"
        style={{
          display: telemetry.protocol.includes('WebSocket') ? 'block' : 'none',
          cursor: getCursorStyle()
        }}
      />

      {/* Connecting status overlay */}
      {status === 'connecting' && (
        <div style={{
          position: 'absolute',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          gap: '16px',
          background: 'rgba(10, 14, 23, 0.88)',
          backdropFilter: 'blur(16px)',
          padding: '28px 36px',
          borderRadius: 'var(--radius-lg)',
          border: '1px solid var(--border-card)',
          boxShadow: '0 20px 40px rgba(0, 0, 0, 0.6)',
          zIndex: 20
        }}>
          <div style={{
            width: '40px',
            height: '40px',
            borderRadius: '50%',
            border: '3px solid rgba(239, 68, 68, 0.2)',
            borderTopColor: 'var(--crimson)',
            animation: 'spin 0.8s linear infinite'
          }} />
          <div style={{ fontSize: '0.98rem', fontWeight: 600, color: '#fff', textAlign: 'center' }}>
            Connecting to {session.alias || session.peerId}...
          </div>
          <div style={{ fontSize: '0.78rem', color: 'var(--text-dim)', textAlign: 'center', maxWidth: '280px' }}>
            Negotiating secure peer-to-peer stream routes...
          </div>
          <button
            type="button"
            className="btn-action"
            onClick={handleExitSession}
            style={{
              marginTop: '4px',
              padding: '7px 20px',
              fontSize: '0.82rem',
              display: 'flex',
              alignItems: 'center',
              gap: '8px',
              background: 'rgba(255, 255, 255, 0.08)',
              border: '1px solid rgba(255, 255, 255, 0.15)',
              borderRadius: 'var(--radius-md)',
              color: '#fff',
              cursor: 'pointer'
            }}
          >
            <Home size={14} />
            <span>Cancel / បោះបង់</span>
          </button>
        </div>
      )}

      {/* Disconnected overlay */}
      {status === 'disconnected' && (
        <div style={{
          position: 'absolute',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          gap: '16px',
          background: 'rgba(10, 14, 23, 0.92)',
          backdropFilter: 'blur(16px)',
          padding: '32px 40px',
          borderRadius: 'var(--radius-lg)',
          border: '1px solid rgba(239, 68, 68, 0.35)',
          boxShadow: '0 20px 40px rgba(0, 0, 0, 0.6)',
          zIndex: 20,
          textAlign: 'center',
          maxWidth: '380px'
        }}>
          <XOctagon size={44} color="var(--crimson)" />
          <div style={{ fontSize: '1.05rem', fontWeight: 700, color: '#fff' }}>
            Session Disconnected
          </div>
          <div style={{ fontSize: '0.82rem', color: 'var(--text-dim)', lineHeight: 1.5 }}>
            Unable to establish or maintain connection. Please verify partner computer is online and network firewall allows WebRTC/UDP traffic.
          </div>
          <button
            type="button"
            className="btn-primary"
            onClick={handleExitSession}
            style={{ marginTop: '8px', display: 'flex', alignItems: 'center', gap: '8px' }}
          >
            <Home size={16} />
            <span>Return to Dashboard</span>
          </button>
        </div>
      )}

      {/* Floating Telemetry HUD */}
      <div className="floating-hud">
        <div className="hud-item">
          <Radio size={13} color="var(--emerald)" />
          <span>{telemetry.protocol}</span>
        </div>
        <div className="hud-item">
          <Activity size={13} color={latencyColor} />
          <span style={{ color: latencyColor }}>{telemetry.latency} ms</span>
        </div>
        <div className="hud-item">
          <Wifi size={13} color="var(--cyan)" />
          <span>{telemetry.fps} FPS</span>
        </div>
        <div className="hud-item">
          <span>{telemetry.resolution}</span>
        </div>
      </div>

      {/* Floating Action Dock */}
      <div className="floating-dock">
        <button
          type="button"
          className="dock-btn"
          onClick={onReturnToDashboard}
          title="Back to Dashboard"
        >
          <Home size={18} />
        </button>

        <button
          type="button"
          className="dock-btn"
          onClick={toggleFullscreen}
          title={isFullscreen ? 'Exit Fullscreen' : 'Fullscreen'}
        >
          {isFullscreen ? <Minimize2 size={18} /> : <Maximize2 size={18} />}
        </button>

        <button
          type="button"
          className="dock-btn"
          onClick={handleToggleCursorMode}
          title={
            cursorMode === 'smooth'
              ? 'Cursor: Ultra-Smooth Hardware (0ms Latency) - Click to cycle'
              : cursorMode === 'remote_only'
              ? 'Cursor: Remote Video Only - Click to cycle'
              : 'Cursor: Aiming Crosshair - Click to cycle'
          }
        >
          {cursorMode === 'smooth' ? (
            <MousePointer2 size={18} color="var(--emerald)" />
          ) : cursorMode === 'remote_only' ? (
            <MousePointer size={18} color="var(--amber)" />
          ) : (
            <Crosshair size={18} color="var(--cyan)" />
          )}
        </button>

        <div className="dock-separator" />

        <button
          type="button"
          className="dock-btn"
          onClick={() => onOpenFileExplorer(session)}
          title="Remote File Transfer"
        >
          <Folder size={18} />
        </button>

        <button
          type="button"
          className="dock-btn"
          onClick={handleWakeScreen}
          title="Wake Remote Display"
        >
          <Sun size={18} />
        </button>

        <button
          type="button"
          className="dock-btn"
          onClick={handleSendWinKey}
          title="Send Windows Key"
        >
          <LayoutGrid size={18} />
        </button>

        <button
          type="button"
          className="dock-btn"
          onClick={handleSendCtrlAltDel}
          title="Send Ctrl+Alt+Del"
        >
          <KeyRound size={18} />
        </button>

        <div className="dock-separator" />

        <button
          type="button"
          className="dock-btn danger"
          onClick={() => onDisconnect(session.id)}
          title="Disconnect Session"
        >
          <XOctagon size={18} />
        </button>
      </div>
    </div>
  );
}
