/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  darkMode: "class",
  theme: {
    extend: {
      fontFamily: {
        sans: ["Inter", "system-ui", "-apple-system", "sans-serif"],
        display: ["Space Grotesk", "Inter", "system-ui", "sans-serif"],
        mono: ["JetBrains Mono", "ui-monospace", "monospace"],
      },
      colors: {
        obsidian: {
          950: "#090A0F",
          900: "#0E1119",
          850: "#121622",
          800: "#171C2B",
          700: "#22293D",
        },
      },
    },
  },
  plugins: [],
};
