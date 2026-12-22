import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import PanelBoundary from './components/PanelBoundary';
import './index.css';

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    {/* In a kiosk there is no other window to go to: never leave a black screen. */}
    <PanelBoundary name="INTERFACE">
      <App />
    </PanelBoundary>
  </React.StrictMode>,
);
