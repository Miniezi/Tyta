use super::*;

const FLAGS: [&str;7] = ["enabled","online","lastSeen","typing","reads","active","entry"];

pub(super) fn administrator(db:&Connection, id:&str)->R<()> {
    if exists(db,"SELECT 1 FROM users WHERE id=? AND admin=1 AND banned=0",[id])? { Ok(()) } else { Err(DENY) }
}
pub(super) fn owner(db:&Connection,id:&str)->R<bool>{exists(db,"SELECT 1 FROM service_config WHERE slot=1 AND owner=?",[id])}
fn allowed(db:&Connection,id:&str)->R<bool>{
    Ok(owner(db,id)? || exists(db,"SELECT 1 FROM visibility WHERE user=? AND allowed=1",[id])?)
}
pub(super) fn audit(db:&Connection,id:&str,action:&str,target:&str,detail:&str,t:i64)->R<()>{
    exec(db,"INSERT INTO audit(actor,action,target,detail,created) VALUES(?,?,?,?,?)",params![id,action,target,detail,t])?;
    Ok(())
}
pub(super) fn settings(db:&Connection,id:&str)->R<Value>{
    administrator(db,id)?;
    let raw=one(db,"SELECT settings FROM visibility WHERE user=?",[id])?;
    let state:Value=serde_json::from_str(raw.as_ref().and_then(|v|v["settings"].as_str()).unwrap_or("{}")).map_err(|_|DB)?;
    let mut result=json!({"allowed":allowed(db,id)?,"invisible":state["enabled"].as_bool().unwrap_or(false)});
    for k in FLAGS { result[k]=json!(state[k].as_bool().unwrap_or(false)); }
    if owner(db,id)? {
        result["admins"]=json!(sql(rows(db,"SELECT u.id,u.name,coalesce(v.allowed,0) AS allowed FROM users u LEFT JOIN visibility v ON v.user=u.id WHERE u.admin=1 AND u.banned=0 AND u.id<>? ORDER BY u.name",[id]))?);
    }
    Ok(result)
}
pub(super) fn change(db:&Connection,id:&str,route:&str,b:&Value,t:i64)->R<Value>{
    administrator(db,id)?;
    if route=="admin/grant" {
        if !owner(db,id)? {return Err(DENY)}
        let target=text(&b["user"],1,80)?;
        administrator(db,target)?;
        if target==id{return Err(BAD)}
        let grant=b["allowed"].as_bool().ok_or(BAD)?;
        exec(db,"INSERT INTO visibility(user,allowed) VALUES(?1,?2) ON CONFLICT(user) DO UPDATE SET allowed=?2,settings=CASE WHEN ?2 THEN settings ELSE '{}' END",params![target,grant])?;
        audit(db,id,route,target,if grant{"Разрешено"}else{"Отозвано"},t)?;
    } else {
        if !allowed(db,id)? {return Err(DENY)}
        if b.get("key").is_none(){
            if let Some(value)=b["invisible"].as_bool(){
                if value{for key in ["online","lastSeen"]{change(db,id,route,&json!({"key":key,"value":true}),t)?;}}
                return change(db,id,route,&json!({"key":"enabled","value":value}),t)
            }
        }
        let key=b["key"].as_str().filter(|k|FLAGS.contains(k)).ok_or(BAD)?;
        let value=b["value"].as_bool().ok_or(BAD)?;
        exec(db,"INSERT INTO visibility(user,settings) VALUES(?1,json_object(?2,json(?3))) ON CONFLICT(user) DO UPDATE SET settings=json_set(settings,'$.'||?2,json(?3))",params![id,key,value.to_string()])?;
        audit(db,id,route,id,&format!("{key}={value}"),t)?;
    }
    Ok(settings(db,id)?)
}
pub(super) fn activity(db:&Connection,id:&str,b:&Value,t:i64)->R<Value>{
    let rid=text(&b["room"],1,80)?;
    let r=room(db,id,rid)?;
    if r["kind"]=="voice"{return Err(BAD)}
    let raw:String=sql(db.query_row("SELECT policy FROM presence_policy WHERE id=?",[id],|r|r.get(0)))?;
    let p:Value=serde_json::from_str(&raw).map_err(|_|DB)?;
    let read=if let Some(mid)=b["read"].as_str(){
        sql(db.query_row("SELECT created FROM messages WHERE id=? AND room=?",params![mid,rid],|r|r.get::<_,i64>(0)).optional())?.unwrap_or(0)
    }else{0};
    if p["online"]!=true{touch(db,id,t)?;}
    exec(db,"INSERT OR IGNORE INTO room_activity(room,user) VALUES(?,?)",params![rid,id])?;
    exec(db,"UPDATE room_activity SET entered=CASE WHEN ?3-visited>15000 AND ?4 THEN ?3 ELSE entered END,visited=?3,published=CASE WHEN ?8 THEN ?3 ELSE 0 END, typing=CASE WHEN ?5 THEN ?3 ELSE typing END,lastRead=CASE WHEN ?6 THEN max(lastRead,?7) ELSE lastRead END WHERE room=?1 AND user=?2",params![rid,id,t,p["entry"]!=true,b["typing"]==true && p["typing"]!=true,p["reads"]!=true,read,p["active"]!=true])?;
    Ok(json!({"ok":true}))
}
pub(super) fn monitor(db:&Connection,id:&str,t:i64)->R<Value>{
    administrator(db,id)?;
    let calls=sql(rows(db,"SELECT (m.role IN ('owner','admin')) AS canKick,c.session,c.user,u.name,r.name AS roomName,c.room,c.muted,h.metrics FROM calls c JOIN users u ON u.id=c.user JOIN rooms r ON r.id=c.room JOIN members m ON m.space=r.space AND m.user=? LEFT JOIN voice_health h ON h.user=c.user AND h.session=c.session AND h.updated>? WHERE r.kind='voice' AND c.expires>? ORDER BY r.name,u.name",params![id,t-30000,t]))?;
    Ok(json!({"calls":calls}))
}
pub(super) fn metrics(db:&Connection,id:&str,b:&Value,t:i64)->R<Value>{
    let sid=text(&b["session"],1,80)?;
    call(db,id,sid,t)?;
    let peers=b["peers"].as_array().filter(|a|a.len()<=8).ok_or(BAD)?;
    let mut clean=Vec::new();
    for p in peers {
        let mut sample=json!({});
        for (key,max) in [("rtt",60000.),("loss",100.)]{
            if !p[key].is_null(){
                let n=p[key].as_f64().filter(|n|(0.0..=max).contains(n)).ok_or(BAD)?;
                sample[key]=json!(n);
            }
        }
        sample["state"]=json!(match p["state"].as_str(){Some("connected")=>"connected",Some("connecting")=>"connecting",_=>"disconnected"});
        clean.push(sample);
    }
    exec(db,"INSERT INTO voice_health(user,session,metrics,updated) VALUES(?,?,?,?) ON CONFLICT(user) DO UPDATE SET session=excluded.session,metrics=excluded.metrics,updated=excluded.updated",params![id,sid,json!(clean).to_string(),t])?;
    Ok(json!({"ok":true}))
}
pub(super) fn kick(db:&Connection,id:&str,b:&Value,t:i64)->R<Value>{
    administrator(db,id)?;
    let target=text(&b["user"],1,80)?;
    let rid=text(&b["room"],1,80)?;
    let r=room(db,id,rid)?;
    member(db,id,r["space"].as_str().ok_or(DENY)?,true)?;
    if exec(db,"DELETE FROM calls WHERE user=? AND room=? AND session=?",params![target,rid,text(&b["session"],1,80)?])?==0{return Err(OLD)}
    audit(db,id,"disconnect_voice",target,rid,t)?;
    Ok(json!({"ok":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owner_grant_and_session_permissions(){
        let db=super::super::tests::fixture();
        let owner="test-owner";
        db.execute("INSERT INTO users(id,login,name,admin,created,seen) VALUES(?,'owner','Owner',1,1,1)",[owner]).unwrap();
        db.execute("UPDATE service_config SET owner=?",[owner]).unwrap();
        db.execute("UPDATE users SET admin=1 WHERE id='b'",[]).unwrap();
        let key="1".repeat(64);
        db.execute("INSERT INTO sessions(hash,user,expires) VALUES(?,'a',100)",[hash(&key)]).unwrap();
        let mut headers=HeaderMap::new();
        headers.insert("cookie",format!("orbita_session={key}").parse().unwrap());
        let ordinary=user(&db,&headers,1).unwrap();
        let spoof=json!({"key":"enabled","value":true,"admin":true,"id":owner});
        assert_eq!(dispatch(&db,&ordinary,"admin/visibility",&spoof,1).unwrap_err(),DENY);
        assert_eq!(change(&db,"b","admin/visibility",&spoof,2).unwrap_err(),DENY);
        let grant=json!({"user":"b","allowed":true});
        assert_eq!(change(&db,"b","admin/grant",&grant,2).unwrap_err(),DENY);
        change(&db,owner,"admin/grant",&grant,3).unwrap();
        assert_eq!(settings(&db,"b").unwrap()["enabled"],false);
        change(&db,"b","admin/visibility",&spoof,4).unwrap();
        for flag in &FLAGS[1..] {
            change(&db,"b","admin/visibility",&json!({"key":flag,"value":true}),5).unwrap();
        }
        activity(&db,"b",&json!({"room":"r","typing":true}),now()).unwrap();
        let v=room_data(&db,"a","r",now()).unwrap();
        assert_eq!(v["activity"],json!([]));
        let b=v["participants"].as_array().unwrap().iter().find(|p|p["id"]=="b").unwrap();
        assert!(b["seen"].is_null());assert_eq!(b["online"],0);
        change(&db,owner,"admin/grant",&json!({"user":"b","allowed":false}),6).unwrap();
        assert_eq!(settings(&db,"b").unwrap()["enabled"],false);
        assert_eq!(change(&db,"b","admin/visibility",&spoof,7).unwrap_err(),DENY);
        assert!(db.execute("DELETE FROM audit",[]).is_err());
    }
}


pub(super) fn touch(db:&Connection,id:&str,t:i64)->R<()>{
    exec(db,"UPDATE users SET seen=?1 WHERE id=?2 AND seen<?1-5000 AND NOT coalesce((SELECT json_extract(policy,'$.online') FROM presence_policy WHERE id=?2),0)",params![t,id])?;
    Ok(())
}
