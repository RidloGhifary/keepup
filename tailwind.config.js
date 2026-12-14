/** @type {import('tailwindcss').Config} */
module.exports = {
  darkMode: "class",
  content: [
    "./docs_site/**/*.{html,js}",
    "./static/**/*.{html,js}",
    "./*.html"
  ],
  theme: {
    extend: {
      colors: {
        status: {
          bg: "#0b0b0c",
          green: "#30d158",
          red: "#ff453a",
          yellow: "#ffd60a",
          blue: "#0a84ff",
        },
      },
      fontFamily: {
        sans: [
          "system-ui",
          "BlinkMacSystemFont",
          '"SF Pro Display"',
          '"SF Pro Text"',
          "sans-serif",
        ],
        mono: [
          '"SF Mono"',
          "ui-monospace",
          "Menlo",
          "Monaco",
          "monospace",
        ],
      },
    },
  },
  plugins: [],
}
