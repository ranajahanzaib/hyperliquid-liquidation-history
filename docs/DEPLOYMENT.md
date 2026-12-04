# Deployment

The supported mode is local research. Run `make setup`, then `make dev` for the Next.js interface. In a second terminal, `make api` starts the Axum service used by cascade and snapshot views. Both services read local generated data; no external database service is required.

`Dockerfile.web`, `Dockerfile.api` and `compose.yaml` provide a multi-container local production build. Run `make setup` before `docker compose up --build`; Compose mounts the generated local data read-only and configures the Next server to proxy cascade calls to Axum. The API has a health check. Configure reverse-proxy TLS, hostnames and deployment secrets outside the repository before any public deployment. Hosted production deployment has not been performed or verified.
