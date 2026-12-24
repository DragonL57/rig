---
version: 1
---

# Product

Use this playbook when a task changes product scope, a user flow, or adds or changes an AI feature. An unchosen default that breaks a rule here is a `must-fix`; a deliberate project choice that differs is a `user decision` with its options and costs, recorded in the project knowledge file.

## Sketch before code

Before code for a product feature, write in the plan:
- the user and the job they already do;
- what they do now instead;
- the smallest end-to-end outcome this change delivers;
- the non-goals;
- the success signal: what the user does differently and how it is observed;
- the failure path: what the user sees or does when the feature cannot deliver.

## Red flags

- **Wrapper product**: a chat box over a general model with no domain data, workflow, or durable state. Name what users still get when the model provider ships the feature natively.
- **Feature theater**: a live-looking surface, dashboard, or claim over a capability that does not exist yet. Label it unfinished or remove it until the capability works.
- **Feature bloat**: an adjacent feature added because it is cheap, with no named user, job, or success signal. Leave it out.
- **AI on autopilot**: an AI step where a form, rule, or computed answer does the job faster, or a chat box as the default interface. Add AI only when it beats the simpler alternative on a named job, and name its model, failure mode, cost, and what the user does when it is wrong.
- **Onboarding as data collection**: a tour, profile, preferences, or integration gate before the first useful result. Ask only for the input that result needs and defer the rest.
- **Unmeasured success**: a KPI tile or dashboard with no decision it supports. Cut it until a user makes a decision from it.
- **Roleless sharing**: a team, sharing, or account feature with no roles, ownership, removal path, or data export. Define who sees and does what, who owns the data, how access ends, and how the user takes their data with them.
