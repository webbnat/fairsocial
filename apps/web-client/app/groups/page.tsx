const groups = [
  { name: "WA Gardening & Outdoors", region: "WA-Perth", topic: "Gardening" },
  { name: "Perth 4WD & Touring", region: "WA-Perth", topic: "4WD" },
];

export default function GroupsPage() {
  return (
    <section>
      <h1>Groups</h1>
      <p className="muted">Rosters stay client-encrypted. Ads on a group board use the explicit region and topic only.</p>
      {groups.map((g) => (
        <article className="card" key={g.name} style={{ marginBottom: 12 }}>
          <h2>{g.name}</h2>
          <p className="muted">{g.region} · {g.topic}</p>
        </article>
      ))}
    </section>
  );
}
