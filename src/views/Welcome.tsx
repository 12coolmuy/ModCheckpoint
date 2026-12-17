import logo from "../../assets/logo-1024.png";
import { IconPlus, IconShield } from "../components/Icons";

export function Welcome({ onAdd, steamFound }: { onAdd: () => void; steamFound: boolean }) {
  const steps = [
    { n: 1, c: "var(--blue)", bg: "var(--blue-soft)", t: "Add your game", d: steamFound ? "Pick it from your Steam library. For known games we already know where the mods live." : "Choose the folders where its mods and settings live." },
    { n: 2, c: "var(--green)", bg: "var(--green-soft)", t: "Save a checkpoint", d: "Like a save point in a game, but for your mod setup. Mark it Stable when everything works." },
    { n: 3, c: "var(--violet)", bg: "var(--violet-soft)", t: "Experiment freely", d: "Mods broke something? See exactly what changed and go back to a working checkpoint in one click." },
  ];
  return (
    <div className="scroll">
      <div className="welcome">
        <img src={logo} alt="" />
        <h1>Save points for your mods</h1>
        <p className="lead">ModCheckpoint remembers every version of your mod setup, so a bad mod or a broken update never costs you a working game again. No Git, no accounts, no internet needed.</p>
        <div className="steps3">
          {steps.map((s) => (
            <div key={s.n} className="card step3">
              <div className="num" style={{ color: s.c, background: s.bg }}>{s.n}</div>
              <h3>{s.t}</h3>
              <p>{s.d}</p>
            </div>
          ))}
        </div>
        <button className="btn primary lg" onClick={onAdd}><IconPlus /> Add your first game</button>
        <p className="faint small" style={{ marginTop: 26 }}><IconShield width={13} style={{ verticalAlign: -2 }} /> Your files are never changed without a safety checkpoint, and everything stays on your PC.</p>
      </div>
    </div>
  );
}
