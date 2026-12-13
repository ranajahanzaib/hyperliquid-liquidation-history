# Deployment

## Supported modes

The supported use is local research. `make setup` prepares dependencies and the sample; `make dev` starts Next.js, and `make api` starts Axum in a second terminal. For a containerized local production build, run `make setup` first so `data/aggregates/sample-overview.json` exists, then:

```sh
docker compose config
docker compose up --build -d
docker compose ps
curl --fail http://127.0.0.1:8080/api/v1/health
curl --fail http://127.0.0.1:3000/api/v1/overview
docker compose logs --tail=100 api web
docker compose down
```

Compose builds `Dockerfile.api` and `Dockerfile.web`, mounts `./data` read-only, waits for the API health check before starting the web service, and binds both published ports to loopback. It is a local multi-container workflow; it does not provision hosted infrastructure. Do not expose the development defaults directly to the public internet.

## Reverse proxy guidance

For a controlled private deployment behind an existing reverse proxy:

1. Terminate TLS at the proxy and use a valid certificate for the chosen hostname.
2. Keep the Compose services bound to loopback or a private container network; allow inbound traffic only from the proxy.
3. Forward HTTPS requests to the web service on port 3000. The browser should use same-origin Next routes; the server-side `ANALYTICS_API_URL` should resolve to the API service on the private network.
4. If clients call Axum directly, publish it only on a private network and set `CORS_ORIGINS` to the exact trusted browser origins. The API defaults to a local development allowlist.
5. Configure proxy request limits and timeouts for bounded analytics requests, preserve the original host/protocol headers, and avoid caching API responses unless the sample revision is part of the cache key.
6. Supply deployment-specific secrets and access controls through the hosting platform; this repository does not define authentication, secret management, or a public service policy.

There is no trusted-proxy, authentication, or production hardening configuration bundled here. Review the API and web exposure before choosing any public deployment. Dataset files are mounted read-only by Compose; rebuild the overview before rollout when changing sample data.

## Operational checks

Use `docker compose config` to render and validate the resolved configuration. Confirm both containers are healthy/running, then use the health and overview requests above. If the API exits, inspect its log for missing or invalid overview JSON and run `make data-process` on the host. If web starts without API connectivity, check `ANALYTICS_API_URL` and API health. If the image builds but cannot start, inspect the container logs and confirm the host has enough memory and disk.

Hosted production deployment has not been performed or verified. A successful local Compose check does not establish production readiness.
