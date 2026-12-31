export default function Home() {
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-4">
      <h1 className="text-4xl font-bold">__NAME__</h1>
      <a className="text-sky-400 underline" href="/api/hello">
        Try the API route
      </a>
    </main>
  );
}
