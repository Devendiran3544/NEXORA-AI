/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{js,ts,jsx,tsx}'],
  darkMode: 'class',
  theme: {
    extend: {
      colors: {
        fluent: {
          dark: '#0f141c',
          card: '#18202c',
          surface: '#1e2838',
          border: 'rgba(255, 255, 255, 0.08)',
          accent: '#0078d4',
          accentHover: '#1084d8',
          accentLight: 'rgba(0, 120, 212, 0.15)',
          muted: '#8e9aa8',
          cyan: '#00d2ff',
          neonGreen: '#00ffaa',
        },
      },
      fontFamily: {
        sans: ['Segoe UI Variable', 'Segoe UI', 'system-ui', 'sans-serif'],
      },
      backdropBlur: {
        mica: '20px',
      },
    },
  },
  plugins: [],
};
