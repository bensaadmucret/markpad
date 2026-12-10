import { useState } from "react";

interface Props {
  onAuth: (
    serverUrl: string,
    email: string,
    password: string,
    register: boolean
  ) => Promise<void>;
  onSkip: () => void;
}

export default function LoginScreen(props: Props) {
  const [serverUrl, setServerUrl] = useState("http://localhost:4000");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [register, setRegister] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      await props.onAuth(serverUrl, email, password, register);
    } catch (e) {
      setError(typeof e === "string" ? e : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="login-screen">
      <div className="login-card">
        <h1>Markpad</h1>
        <p className="login-sub">
          Connecte-toi pour synchroniser tes notes, ou continue hors ligne.
        </p>
        <label>Serveur de sync</label>
        <input
          value={serverUrl}
          onChange={(e) => setServerUrl(e.target.value)}
          placeholder="http://localhost:4000"
        />
        <label>Email</label>
        <input
          type="email"
          value={email}
          onChange={(e) => setEmail(e.target.value)}
          placeholder="toi@exemple.com"
        />
        <label>Mot de passe</label>
        <input
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          placeholder="8 caractères minimum"
          onKeyDown={(e) => e.key === "Enter" && submit()}
        />
        {error && <div className="login-error">{error}</div>}
        <button className="login-submit" disabled={busy} onClick={submit}>
          {busy
            ? "Connexion en cours… (peut prendre quelques secondes)"
            : register
              ? "Créer un compte"
              : "Se connecter"}
        </button>
        <a className="link-btn" onClick={() => setRegister(!register)}>
          {register
            ? "Déjà un compte ? Se connecter"
            : "Pas de compte ? S'inscrire"}
        </a>
        <a className="link-btn dim" onClick={props.onSkip}>
          Continuer hors ligne →
        </a>
      </div>
    </div>
  );
}
