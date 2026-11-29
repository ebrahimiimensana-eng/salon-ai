# Barbershop

**Open-source booking and shop management for barbershops, built with a Rust API and a React frontend.**

Barbershop lets customers find a barber and book a time, lets barbers run a public profile, and lets shop owners manage their staff, chairs, services, and opening hours. It is passwordless, self-hostable, and designed so that two customers can never book the same barber at the same time.

This project is a rewrite of [aharoJ/barbershop](https://github.com/aharoJ/barbershop) (originally Spring Boot and Next.js) using **Rust (Axum, SQLx, PostgreSQL)** and **React (Vite, plain JavaScript)**. It follows the original's data model and design decisions, and adds the service catalog and appointment booking that the original had planned but not yet built.

---

## Why this project matters

Independent barbershops and small salons are a huge, underserved software market. Most of them either run on paper and phone calls, or they pay recurring fees to closed platforms that own their customer relationships. This project is useful to the open-source ecosystem for several reasons.

**1. It is a complete, readable reference for a real-world scheduling system.**
Appointment booking looks simple and is not. It involves timezones, daylight saving time, opening hours that differ per day, overlapping appointments, cancellations, and staff leaving a shop. This codebase shows one coherent way to handle all of that end to end, in a few thousand lines you can read in an afternoon.

**2. It shows how to prevent double-booking correctly.**
Many booking apps only check availability in application code, which breaks when two requests arrive at the same moment. Here the final guarantee lives in the database: PostgreSQL rejects overlapping appointments for the same barber with an `EXCLUDE USING gist` constraint. The application also computes the free slots and validates the requested time, but even a race condition cannot produce a double booking.

**3. It demonstrates a modern Rust and React stack on a "normal" business problem.**
Most Rust web examples are to-do lists or benchmarks. This is a multi-role application with authentication, authorization, transactions, migrations, and a real UI. It is a practical starting point for developers who want to build ordinary business software in Rust.

**4. It models identity and roles in a way that matches how shops really work.**
- There is no separate "owner account type". Ownership is a **membership** in a shop, so one person can be a customer, a barber, and a shop owner at once.
- A shop can add a barber who has no account yet (a "ghost" profile). That barber can claim the profile later by signing in with the same email.
- Barbers can work independently or belong to a shop, and shops can invite existing barbers, who must accept.

**5. It is passwordless by design.**
Sign-in uses one-time magic links and an HttpOnly session cookie. There are no passwords to leak, reset, or hash. Account deletion anonymizes personal data instead of leaving it behind.

**6. It is self-hostable and AGPL-licensed.**
A shop or a small developer can run it on a modest server with Docker Compose. The AGPL-3.0 license means improvements made to hosted versions flow back to the community instead of disappearing into a closed product.

This is an early-stage project, not a finished commercial product. See [Current limitations](#current-limitations) for what is missing.

---

## Features

**Customers**
- Browse open shops and listed barbers
- Pick a service, a barber, and a date, then see real free time slots in the shop's own timezone
- Book and cancel appointments from a personal dashboard

**Barbers**
- Enroll with specialties, experience, and an optional license number
- Choose visibility: draft (hidden), listed (public), or unlisted (link only)
- Accept or decline shop invitations, and see their own schedule

**Shop owners, managers, and staff**
- Create and edit a shop; activate, suspend, close, or delete it
- Set opening hours (split shifts supported), services with price and duration, and named seats
- Add barbers by invitation or as unclaimed profiles
- Manage the team with three roles: owner, manager, staff
- See and cancel upcoming appointments

**Platform**
- Passwordless magic-link login, with a rate limit of 3 link requests per 15 minutes per email
- Soft delete and anonymization for accounts and shops
- Times stored in UTC; slots computed at query time from each shop's timezone

---

## Architecture

```
frontend/   React + Vite (plain JavaScript), React Router, no UI framework
backend/    Rust, Axum, SQLx, PostgreSQL
  src/
    main.rs       routes, configuration, CORS, migrations on start
    auth.rs       magic links, sessions, the AuthUser extractor
    profiles.rs   profiles, barber enrollment, public barber pages
    shops.rs      shops, memberships, seats, barbers, invitations, hours
    booking.rs    service catalog, availability, appointments
    error.rs      one error type mapped to JSON responses
  migrations/     SQL schema
  tests/e2e.py    end-to-end API test
```

Key design choices:
- **UUID primary keys** and **timestamps in UTC** throughout.
- **Authorization by shop membership**, checked on every protected shop endpoint.
- **Availability is computed, not stored.** Opening hours are converted to UTC using the shop's IANA timezone inside PostgreSQL, so daylight saving changes are handled correctly.
- **Defense in depth for bookings:** the server only accepts a start time it would itself offer, and the database constraint is the last line of defense.
- **Session cookie:** `HttpOnly`, `SameSite=Lax`, with only a hash of the session token stored in the database. The API accepts JSON bodies and a CORS allowlist for the configured frontend origin.

---

## Getting started

### Option 1: Docker

```bash
docker compose up --build
```
Open http://localhost:3000.

### Option 2: Run locally

Requirements: Rust 1.80 or newer, Node.js 20 or newer, PostgreSQL 14 or newer.

```bash
# 1. Create a database
createdb barbershop    # or use any PostgreSQL database you prefer

# 2. Start the API (migrations run automatically)
cd backend
export DATABASE_URL=postgres://barber:barber@localhost:5432/barbershop
export FRONTEND_URL=http://localhost:5173
cargo run              # listens on :8080

# 3. Start the frontend
cd frontend
npm install
npm run dev            # http://localhost:5173, proxies /api to :8080
```

### First steps in the app
1. Open the site and choose **Sign in**. With no email provider configured, the login page shows a link you can click directly (development mode).
2. In **Dashboard → My shops**, create a shop.
3. Open the shop, then add opening hours, a service, and a barber, and press **Activate shop**.
4. Sign in as a second user (another email, in a private window) and book an appointment.

### Configuration

| Variable | Default | Purpose |
|---|---|---|
| `DATABASE_URL` | required | PostgreSQL connection string |
| `FRONTEND_URL` | `http://localhost:5173` | Used to build magic links and the CORS allowlist |
| `BIND` | `0.0.0.0:8080` | API listen address |
| `COOKIE_SECURE` | `false` | Set to `true` when served over HTTPS |
| `DEV_RETURN_LINK` | `true` | Returns the magic link in the API response. **Must be `false` in production.** |

---

## API overview

All routes are under `/api`. Routes that change data require a signed-in session.

| Area | Examples |
|---|---|
| Auth | `POST /auth/magic-link/request`, `POST /auth/magic-link/verify`, `POST /auth/logout`, `GET /auth/me` |
| Profiles | `GET/PATCH/DELETE /profiles/me`, `POST /profiles/me/enroll-barber`, `GET /profiles/barbers/{slug}` |
| Shops | `GET/POST /shops`, `GET /shops/slug/{slug}`, `PATCH /shops/{id}`, `POST /shops/{id}/activate` |
| Shop data | `/shops/{id}/hours`, `/services`, `/seats`, `/barbers`, `/memberships` |
| Booking | `GET /shops/{id}/availability`, `POST /appointments`, `GET /appointments/me`, `POST /appointments/{id}/cancel` |

Errors are returned as JSON: `{ "error": "message" }`.

---

## Testing

With PostgreSQL and the API running:

```bash
python3 backend/tests/e2e.py
```

The script exercises sign-in, shop setup, availability, booking, double-booking rejection, cancellation, invitations, roles, account deletion, and rate limiting against the live API.

---

## Current limitations

- **No email delivery yet.** Add an SMTP or email-API sender in `auth::request_link` before going live.
- **No Google or GitHub sign-in.** The original had it; it needs your own OAuth credentials.
- **No payments, reviews, photo uploads, or notifications.**
- **No automated unit tests or CI** beyond the end-to-end script.
- **Slots use a fixed 30-minute grid**, and appointments are single-barber, single-service.
- **Rate limiting** covers magic-link requests only.
- **Not security-audited.** Review it before using it with real customer data.

## Roadmap ideas

Email delivery, OAuth login, email and SMS reminders, reviews, payments, barber-specific schedules and days off, recurring appointments, and a proper CI pipeline.

## Contributing

Issues and pull requests are welcome. Please keep changes small and focused, and run the end-to-end script before opening a pull request.

## License and credits

Licensed under the **GNU Affero General Public License v3.0** (see `LICENSE`). If you run a modified version as a network service, you must offer its source code to your users.

Based on the design and data model of [aharoJ/barbershop](https://github.com/aharoJ/barbershop). Thanks to its author for the original concept.
