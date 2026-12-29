import { AGENTS_DOCS, DOCS, onSite } from '../links';
import './More.css';

const MORE = [
  { name: 'Any model', text: 'ChatGPT sign-in, OpenRouter, a provider’s key, or a local server such as Ollama. Switch with /model', href: `${DOCS}/install` },
  { name: 'Your rules', text: 'On macOS and Linux commands run in a sandbox with no network. What rig may do is set by you, never by the repository', href: `${DOCS}/modes` },
  { name: 'Several agents', text: 'One task split between agents that work at once, with long commands left in the background', href: `${DOCS}/tools` },
  { name: 'Answers you can press', text: 'Tables, formulas, sliders and buttons, drawn in the terminal as the model writes', href: `${DOCS}/usage#the-screen` },
  { name: 'rig decide', text: 'A quick choice for a script or another agent: a question in, one of your options out', href: AGENTS_DOCS },
  { name: 'Beside other agents', text: 'How its GitHub Action differs from theirs, and what rig leaves out on purpose', href: `${DOCS}/compare` },
];

/** The rest, a row each, to the page that tells it. */
export function More() {
  return (
    <section className="more wrap" aria-labelledby="more-title">
      <h2 id="more-title">Also in it</h2>
      <ul>
        {MORE.map(({ name, text, href }) => (
          <li key={name}>
            <h3><a href={onSite(href)}>{name}</a></h3>
            <p>{text}</p>
          </li>
        ))}
      </ul>
    </section>
  );
}
