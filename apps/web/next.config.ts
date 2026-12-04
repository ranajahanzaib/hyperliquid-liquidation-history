import type { NextConfig } from "next";
const nextConfig: NextConfig = {
  poweredByHeader: false,
  output: "standalone",
  webpack(config) {
    config.watchOptions = {
      ...config.watchOptions,
      ignored: [
        "**/node_modules/**",
        "**/.pnpm-store/**",
        "**/.git/**",
        "**/target/**",
      ],
    };
    return config;
  },
};
export default nextConfig;
