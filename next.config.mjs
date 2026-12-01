/** @type {import('next').NextConfig} */
const basePath = process.env.NEXT_PUBLIC_BASE_PATH || '';
// Stamps data URLs so every deploy busts browser caches.
const dataVersion = (process.env.VERCEL_GIT_COMMIT_SHA || process.env.GITHUB_SHA || String(Date.now())).slice(0, 12);

export default {
  // A static site: works on Vercel, GitHub Pages or any file host.
  output: 'export',
  basePath,
  trailingSlash: true,
  images: { unoptimized: true },
  reactStrictMode: true,
  env: { NEXT_PUBLIC_DATA_VERSION: dataVersion },
};
