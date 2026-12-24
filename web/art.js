const palette = ['#ff692f','#ff94bf','#92ebcd','#ffdf46','#b7a3ff','#c6f47c','#8ed8ff'];
const shapes = [
 '<circle cx="40" cy="41" r="32"/>',
 '<path d="M40 11C56 -3 70 11 63 26C83 26 81 53 64 53C74 70 52 82 40 68C28 82 6 70 16 53C-1 53 -3 26 17 26C10 11 24 -3 40 11Z"/><circle cx="40" cy="40" r="22" fill="#ffdd4e"/>',
 '<path d="M10 34C5 8 25 6 40 6S75 8 70 34C68 54 48 73 40 73S12 54 10 34Z"/>',
 '<path d="M34 10Q40 -2 46 10L54 25 71 27Q81 29 73 38L60 50 63 67Q64 78 54 72L40 64 26 72Q16 78 17 67L20 50 7 38Q-1 29 9 27L26 25Z"/>',
 '<path d="M10 39Q10 7 40 7T70 39V68Q70 79 58 68Q52 61 46 69Q40 77 34 69Q28 61 22 68Q10 79 10 68Z"/>',
 '<path d="M40 21C20 -8 -2 18 7 38Q14 53 40 73Q66 53 73 38C82 18 60 -8 40 21Z"/>',
 '<path d="M6 48Q3 31 16 27L20 8 35 18Q40 16 45 18L60 8 64 27Q77 31 74 48Q72 70 40 70T6 48Z"/>'
];

function avatar(i) {
 const eyes=[
  '<path d="M31 31v10m18-10v10" stroke-width="6"/>',
  '<path d="M33 35v6m14-6v6" stroke-width="4"/>',
  '<ellipse cx="26" cy="36" rx="6" ry="12" transform="rotate(-36 26 36)"/><ellipse cx="54" cy="36" rx="6" ry="12" transform="rotate(36 54 36)"/>',
  '<path d="M33 36v6m12-2 7-4" stroke-width="4"/>',
  '<ellipse cx="32" cy="34" rx="9" ry="13" fill="white"/><ellipse cx="49" cy="34" rx="9" ry="13" fill="white"/><circle cx="35" cy="37" r="4"/><circle cx="52" cy="37" r="4"/>',
  '<path d="M14 31H66M16 31Q18 48 27 48T39 31M41 31Q42 48 52 48T64 31"/>',
  '<path d="M24 39l7 3-7 3m32-6-7 3 7 3M5 45l10 3M5 54h10m50-6 10-3M65 54h10"/>'
 ];
 const smile=['M23 47Q40 72 57 47M21 49l5-4m28 0 5 4','M32 46Q40 56 48 46','M34 54Q40 59 46 54','M32 47Q40 60 49 47','M34 53Q40 59 46 53','M33 53Q40 61 47 53','M30 50Q35 58 40 50Q45 58 50 50'];
 return `<svg class="avatar" viewBox="0 0 80 80" aria-hidden="true">
 <g stroke="#191714" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
 <g fill="${palette[i]}">${shapes[i]}</g>
 <g fill="#191714">${eyes[i]}</g>
 <path d="${smile[i]}" fill="none"/>
 ${i===0?'<path d="M6 39C5 -6 75 -6 74 39" stroke-width="6" fill="none"/><g fill="#fff8e9"><rect x="2" y="31" width="12" height="23" rx="5"/><rect x="66" y="31" width="12" height="23" rx="5"/></g>':''}
 </g></svg>`;
}

// Original abstract sleeve designs, shared by every simulated profile.
function cover(i) {
 const designs = [
 ['#1b1961','#f575ac','<circle cx="50" cy="45" r="23" fill="#ffd7a3"/><path d="M0 50 18 42 46 69 70 53 100 48V100H0" fill="#52367f"/><path d="M0 63 27 72 43 70 100 55V100H0" fill="#191738"/>'],
 ['#ff3919','#9c0618','<g fill="#1e1015"><circle cx="54" cy="37" r="25"/><path d="M29 36 23 48 28 51 30 63 41 66 40 74Q12 72 2 100H100Q94 76 74 70L70 48Z"/><path d="M19 11 67 34 19 24 76 55 15 38 90 60 8 44Z"/></g><path d="M22 40 55 45" stroke="#ff3d1a" stroke-width="3"/>'],
 ['#161922','#080910',Array.from({length:5},(_,k)=>'<path d="M-5 50Q10 50 15 50 C28 50 28 '+(k*8)+' 35 50S45 108 52 50 65 '+(32+k*8)+' 70 50T105 50" fill="none" stroke="#eee" stroke-width="1.5"/>').join('')],
 ['#0089bf','#061333','<path d="M0 15Q30 -4 100 24V0H0" fill="#85e5fc"/><g transform="rotate(-22 50 50)"><rect x="34" y="25" width="32" height="52" fill="#82e2fc"/><path d="M34 25 57 34V85L34 77" fill="#032444"/></g>'],
 ['#191820','#a07035','<ellipse cx="50" cy="50" rx="39" ry="33" fill="#18171c" stroke="#fcdc8b" stroke-width="4"/><path d="M11 46Q50 32 89 46L86 60 14 56Z" fill="#f5da99"/><path d="M50 17V83" stroke="#fff" stroke-width="3"/>'],
 ['#ffa4b9','#ffeac6','<circle cx="73" cy="26" r="15" fill="#fff5c3"/><path d="M0 42Q42 36 100 70V100H0" fill="#f47888"/><path d="M0 92Q42 53 100 62V100H0" fill="#5c3b66"/>'],
 ['#203b4f','#65ecb4','<circle cx="50" cy="53" r="29" fill="#ffefc1"/><path d="M0 100 18 54 37 84 54 68 67 83 90 44 100 79V100" fill="#143442"/>']
 ];
 const [a,b,art]=designs[i];
 const svg=`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><linearGradient id="g" x2="0" y2="1"><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient><rect width="100" height="100" fill="url(#g)"/>${art}</svg>`;
 return '<img alt="" class="cover" src="data:image/svg+xml,'+encodeURIComponent(svg)+'">';
}
